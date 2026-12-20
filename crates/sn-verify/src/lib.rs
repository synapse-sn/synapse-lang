//! Synapse Lang (`.sn` v2.0) 계약 검증 엔진 (`sn-verify`, 외부 크레이트 0개)
//! - 함수 `requires` 가정 -> 본문 구간 실행(경로 민감 `if`) -> `ensures` / `struct invariant` 수학적 검증
//! - Refuted(거짓 계약 / 0 나눗셈)는 무조건 거부, Unknown은 strict 모드 거부 / 비엄격 모드 가정 목록 강제 기록

pub mod config;
pub mod interval;

use std::collections::HashMap;

use sn_mir::{
    AssumptionKind, MirAssumption, MirContractKind, MirExpr, MirFunction, MirModule, MirStmt,
    MirStruct, MirType,
};

use config::MAX_LOOP_WIDEN_ITERS;
use interval::{assume_constraint, check_predicate, eval_interval, expr_as_key, AbsEnv, Interval, TriBool};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationIssue {
    pub fn_name: String,
    pub severity: String, // "error" | "assumption"
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct VerificationVerdict {
    pub ok: bool,
    pub proved_clauses: usize,
    pub refuted_clauses: usize,
    pub unknown_clauses: usize,
    pub issues: Vec<VerificationIssue>,
    pub assumptions: Vec<MirAssumption>,
}

/// 모듈 내 모든 함수의 사전/사후 조건, 구조체 불변식 및 0 나눗셈 안전성을 검증한다.
pub fn verify_module(module: &MirModule, strict: bool) -> VerificationVerdict {
    let mut struct_map: HashMap<&str, &MirStruct> = HashMap::new();
    for s in &module.structs {
        struct_map.insert(s.name.as_str(), s);
    }

    let mut verdict = VerificationVerdict {
        ok: true,
        proved_clauses: 0,
        refuted_clauses: 0,
        unknown_clauses: 0,
        issues: Vec::new(),
        assumptions: module.assumptions.clone(),
    };

    for f in &module.functions {
        verify_function(f, &struct_map, strict, &mut verdict);
    }

    if strict {
        for asm in &verdict.assumptions {
            if matches!(asm.kind, AssumptionKind::FfiAxiom) {
                verdict.ok = false;
                verdict.unknown_clauses += 1;
                verdict.issues.push(VerificationIssue {
                    fn_name: asm.subject.clone(),
                    severity: "error".to_string(),
                    message: format!(
                        "[strict] 외부 FFI 가정('{}')은 엄격 모드에서 허용되지 않습니다: {}",
                        asm.subject, asm.detail
                    ),
                });
            }
        }
    }

    verdict
}

fn verify_function(
    f: &MirFunction,
    struct_map: &HashMap<&str, &MirStruct>,
    strict: bool,
    verdict: &mut VerificationVerdict,
) {
    let mut env = AbsEnv::default();
    for p in &f.params {
        match p.ty.unwrap_security() {
            MirType::U64 => env.set(p.name.clone(), Interval::range(0, i64::MAX as i128)),
            MirType::I32 => env.set(p.name.clone(), Interval::range(i32::MIN as i128, i32::MAX as i128)),
            MirType::Bool => env.set(p.name.clone(), Interval::range(0, 1)),
            _ => {}
        }
    }

    // 1) requires 사전 조건 가정 주입
    for req in &f.requires {
        assume_constraint(&mut env, req, true);
    }

    // 2) 본문 실행 및 반환 경로 수집
    let mut returns: Vec<(AbsEnv, MirExpr)> = Vec::new();
    let mut div_zero_risks = Vec::new();
    let mut struct_checks: Vec<(String, AbsEnv, Vec<(String, MirExpr)>)> = Vec::new();

    exec_stmts(
        &f.body,
        &mut env,
        &mut returns,
        &mut div_zero_risks,
        &mut struct_checks,
        struct_map,
    );

    for risk in div_zero_risks {
        verdict.refuted_clauses += 1;
        verdict.ok = false;
        verdict.issues.push(VerificationIssue {
            fn_name: f.name.clone(),
            severity: "error".to_string(),
            message: risk,
        });
    }

    // 3) 구조체 불변식(`struct invariant`) 검증
    for (sname, s_env, fields) in struct_checks {
        if let Some(st) = struct_map.get(sname.as_str()) {
            if let Some(ref inv_expr) = st.invariant {
                let mut check_env = s_env.clone();
                let mut dummy = Vec::new();
                for (fname, fexpr) in &fields {
                    let fv = eval_interval(fexpr, &s_env, &mut dummy);
                    check_env.set(fname.clone(), fv);
                    if let Some(fk) = expr_as_key(fexpr) {
                        check_env.aliases.insert(fname.clone(), fk);
                    }
                }
                match check_predicate(inv_expr, &check_env) {
                    TriBool::Proved => verdict.proved_clauses += 1,
                    TriBool::Refuted(reason) => {
                        verdict.refuted_clauses += 1;
                        verdict.ok = false;
                        verdict.issues.push(VerificationIssue {
                            fn_name: f.name.clone(),
                            severity: "error".to_string(),
                            message: format!("구조체 '{sname}' 불변식 위반: {reason}"),
                        });
                    }
                    TriBool::Unknown(reason) => {
                        handle_unknown(
                            &f.name,
                            &format!("구조체 '{sname}' 불변식 미확정: {reason}"),
                            strict,
                            verdict,
                        );
                    }
                }
            }
        }
    }

    // 4) ensures 사후 조건 검증 (반환 경로별 전수 확인)
    if f.ensures.is_empty() || returns.is_empty() {
        return;
    }

    for ens in &f.ensures {
        let ok_binder = match &ens.kind {
            MirContractKind::Ensures { ok_binder } => ok_binder.as_deref(),
            _ => None,
        };

        for (ret_env, ret_expr) in &returns {
            let mut check_env = ret_env.clone();
            let mut dummy = Vec::new();
            let rv = eval_interval(ret_expr, ret_env, &mut dummy);
            check_env.set("result".to_string(), rv);

            // ok(s) => ... 바인더 지원 (`Ok(ClipScore { guild_id: guild, value: clean })`)
            if let Some(binder) = ok_binder {
                let inner = match ret_expr {
                    MirExpr::OkVal(x) => x.as_ref(),
                    other => other,
                };
                if let MirExpr::StructInit(_sname, fields) = inner {
                    for (fname, fexpr) in fields {
                        let fv = eval_interval(fexpr, ret_env, &mut dummy);
                        check_env.set(format!("{binder}.{fname}"), fv);
                        if let Some(fk) = expr_as_key(fexpr) {
                            check_env.aliases.insert(format!("{binder}.{fname}"), fk);
                        }
                    }
                } else {
                    check_env.set(binder.to_string(), rv);
                }
            }

            match check_predicate(&ens.expr, &check_env) {
                TriBool::Proved => verdict.proved_clauses += 1,
                TriBool::Refuted(reason) => {
                    verdict.refuted_clauses += 1;
                    verdict.ok = false;
                    verdict.issues.push(VerificationIssue {
                        fn_name: f.name.clone(),
                        severity: "error".to_string(),
                        message: format!("함수 '{}' ensures 사후 조건 위반: {reason}", f.name),
                    });
                }
                TriBool::Unknown(reason) => {
                    handle_unknown(
                        &f.name,
                        &format!("함수 '{}' ensures 미확정: {reason}", f.name),
                        strict,
                        verdict,
                    );
                }
            }
        }
    }
}

fn handle_unknown(fn_name: &str, msg: &str, strict: bool, verdict: &mut VerificationVerdict) {
    verdict.unknown_clauses += 1;
    verdict.assumptions.push(MirAssumption {
        kind: AssumptionKind::UnprovedClause,
        subject: fn_name.to_string(),
        detail: msg.to_string(),
    });
    if strict {
        verdict.ok = false;
        verdict.issues.push(VerificationIssue {
            fn_name: fn_name.to_string(),
            severity: "error".to_string(),
            message: format!("[strict] {msg}"),
        });
    } else {
        verdict.issues.push(VerificationIssue {
            fn_name: fn_name.to_string(),
            severity: "assumption".to_string(),
            message: msg.to_string(),
        });
    }
}

fn exec_stmts(
    stmts: &[MirStmt],
    env: &mut AbsEnv,
    returns: &mut Vec<(AbsEnv, MirExpr)>,
    div_zero_risks: &mut Vec<String>,
    struct_checks: &mut Vec<(String, AbsEnv, Vec<(String, MirExpr)>)>,
    struct_map: &HashMap<&str, &MirStruct>,
) {
    for st in stmts {
        if env.unreachable {
            break;
        }
        match st {
            MirStmt::Let { name, value, .. } => {
                collect_struct_inits(value, env, struct_checks);
                let val_iv = eval_interval(value, env, div_zero_risks);
                env.set(name.clone(), val_iv);
                if let Some(src_key) = expr_as_key(value) {
                    env.aliases.insert(name.clone(), src_key);
                }
            }
            MirStmt::Assign { name, value } => {
                collect_struct_inits(value, env, struct_checks);
                let val_iv = eval_interval(value, env, div_zero_risks);
                env.set(name.clone(), val_iv);
                env.aliases.remove(name);
            }
            MirStmt::If { cond, then_body, else_body } => {
                let mut t_env = env.clone();
                let mut e_env = env.clone();
                assume_constraint(&mut t_env, cond, true);
                assume_constraint(&mut e_env, cond, false);
                exec_stmts(then_body, &mut t_env, returns, div_zero_risks, struct_checks, struct_map);
                exec_stmts(else_body, &mut e_env, returns, div_zero_risks, struct_checks, struct_map);
                *env = t_env.join(&e_env);
            }
            MirStmt::While { cond, invariant, body } => {
                let mut loop_env = env.clone();
                if let Some(ref inv) = invariant {
                    assume_constraint(&mut loop_env, inv, true);
                }
                for _ in 0..MAX_LOOP_WIDEN_ITERS {
                    let prev = loop_env.clone();
                    let mut body_env = loop_env.clone();
                    assume_constraint(&mut body_env, cond, true);
                    exec_stmts(body, &mut body_env, returns, div_zero_risks, struct_checks, struct_map);
                    let next = loop_env.join(&body_env);
                    if next.vars == prev.vars {
                        break;
                    }
                    loop_env = next;
                }
                assume_constraint(&mut loop_env, cond, false);
                *env = loop_env;
            }
            MirStmt::Return(Some(expr)) => {
                collect_struct_inits(expr, env, struct_checks);
                let _ = eval_interval(expr, env, div_zero_risks);
                returns.push((env.clone(), expr.clone()));
                env.unreachable = true;
            }
            MirStmt::Return(None) => {
                env.unreachable = true;
            }
            MirStmt::ExprStmt(expr) => {
                collect_struct_inits(expr, env, struct_checks);
                let _ = eval_interval(expr, env, div_zero_risks);
            }
        }
    }
}

fn collect_struct_inits(
    expr: &MirExpr,
    env: &AbsEnv,
    out: &mut Vec<(String, AbsEnv, Vec<(String, MirExpr)>)>,
) {
    match expr {
        MirExpr::StructInit(name, fields) => {
            out.push((name.clone(), env.clone(), fields.clone()));
        }
        MirExpr::OkVal(inner) | MirExpr::ErrVal(inner) | MirExpr::Try(inner) => {
            collect_struct_inits(inner, env, out);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sn_mir::{EffectKind, MirBinOp, MirContractClause, MirParam, MirTransport};

    fn make_fn(name: &str, req: Vec<MirExpr>, ens: MirExpr, body: Vec<MirStmt>) -> MirFunction {
        MirFunction {
            name: name.to_string(),
            is_pub: true,
            params: vec![MirParam { name: "x".to_string(), ty: MirType::I32 }],
            ret_type: MirType::I32,
            effects: vec![EffectKind::Pure],
            requires: req,
            ensures: vec![MirContractClause {
                kind: MirContractKind::Ensures { ok_binder: None },
                expr: ens,
            }],
            body,
            transport: MirTransport::Wasm,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        }
    }

    #[test]
    fn proves_valid_interval_and_refutes_false_contract() {
        let valid_fn = make_fn(
            "double_score",
            vec![MirExpr::Binary(
                MirBinOp::And,
                Box::new(MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(0)))),
                Box::new(MirExpr::Binary(MirBinOp::Le, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(100)))),
            )],
            MirExpr::Binary(
                MirBinOp::And,
                Box::new(MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("result".into())), Box::new(MirExpr::Int(0)))),
                Box::new(MirExpr::Binary(MirBinOp::Le, Box::new(MirExpr::Var("result".into())), Box::new(MirExpr::Int(200)))),
            ),
            vec![MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Mul,
                Box::new(MirExpr::Var("x".into())),
                Box::new(MirExpr::Int(2)),
            )))],
        );

        let mod_ok = MirModule {
            name: "ok".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![valid_fn],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        };
        let v_ok = verify_module(&mod_ok, true);
        assert!(v_ok.ok, "유효 계약은 통과해야 함: {:?}", v_ok.issues);
        assert_eq!(v_ok.proved_clauses, 1);

        // 거짓 사후 조건 (result <= 50)
        let bad_fn = make_fn(
            "bad_score",
            vec![MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(60)))],
            MirExpr::Binary(MirBinOp::Le, Box::new(MirExpr::Var("result".into())), Box::new(MirExpr::Int(50))),
            vec![MirStmt::Return(Some(MirExpr::Var("x".into())))],
        );
        let mod_bad = MirModule { functions: vec![bad_fn], ..mod_ok };
        let v_bad = verify_module(&mod_bad, true);
        assert!(!v_bad.ok);
        assert_eq!(v_bad.refuted_clauses, 1);
    }

    #[test]
    fn detects_possible_division_by_zero() {
        let div_fn = make_fn(
            "div_risky",
            vec![],
            MirExpr::Bool(true),
            vec![MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Div,
                Box::new(MirExpr::Int(100)),
                Box::new(MirExpr::Var("x".into())),
            )))],
        );
        let m = MirModule {
            name: "d".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![div_fn],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        };
        let v = verify_module(&m, true);
        assert!(!v.ok);
        assert!(v.issues.iter().any(|i| i.message.contains("0 나눗셈")));
    }
}
