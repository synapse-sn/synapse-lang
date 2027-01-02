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
use interval::{
    assume_constraint, bind_expr_relations, check_predicate, eval_interval, expr_as_key, AbsEnv,
    Interval, TriBool,
};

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

/// 모듈 내 모든 함수의 사전/사후 조건, 구조체 불변식, `prove`, `#[total]`/`decreases` 및 0 나눗셈 안전성을 검증한다.
pub fn verify_module(module: &MirModule, strict: bool) -> VerificationVerdict {
    verify_module_with_options(module, strict, strict)
}

/// `forbid_unsafe`를 별도 제어할 수 있는 검증 진입점 (`strict` 모드에서는 자동 강제).
pub fn verify_module_with_options(
    module: &MirModule,
    strict: bool,
    forbid_unsafe: bool,
) -> VerificationVerdict {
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

    let reject_unsafe = strict || forbid_unsafe;
    let existing = verdict.assumptions.clone();
    for asm in &existing {
        if strict && matches!(asm.kind, AssumptionKind::FfiAxiom) {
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
        if reject_unsafe && matches!(asm.kind, AssumptionKind::UnsafeBlock) {
            verdict.ok = false;
            verdict.refuted_clauses += 1;
            verdict.issues.push(VerificationIssue {
                fn_name: asm.subject.clone(),
                severity: "error".to_string(),
                message: format!(
                    "[forbid-unsafe] unsafe 블록('{}')은 엄격/안전 검증 모드에서 허용되지 않습니다 (E86): {}",
                    asm.subject, asm.detail
                ),
            });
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

    // 2) 본문 실행 및 반환 경로·prove·decreases·unsafe 수집
    let is_total = f
        .ensures
        .iter()
        .any(|e| matches!(e.kind, MirContractKind::Total));
    let mut returns: Vec<(AbsEnv, MirExpr)> = Vec::new();
    let mut div_zero_risks = Vec::new();
    let mut struct_checks: Vec<StructInitCheck> = Vec::new();
    let mut ctx = ExecCtx {
        fn_name: &f.name,
        is_total,
        strict,
        check_assertions: true,
        returns: &mut returns,
        div_zero_risks: &mut div_zero_risks,
        struct_checks: &mut struct_checks,
        verdict,
        break_env: None,
        continue_env: None,
    };

    exec_stmts(&f.body, &mut env, &mut ctx);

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
        if matches!(ens.kind, MirContractKind::Total) {
            continue;
        }
        let ok_binder = match &ens.kind {
            MirContractKind::Ensures { ok_binder } => ok_binder.as_deref(),
            _ => None,
        };

        for (ret_env, ret_expr) in &returns {
            let mut check_env = ret_env.clone();
            let mut dummy = Vec::new();
            let rv = eval_interval(ret_expr, ret_env, &mut dummy);
            check_env.set("result".to_string(), rv);
            bind_expr_relations(&mut check_env, "result", ret_expr);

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

type StructInitCheck = (String, AbsEnv, Vec<(String, MirExpr)>);

struct ExecCtx<'a> {
    fn_name: &'a str,
    is_total: bool,
    strict: bool,
    check_assertions: bool,
    returns: &'a mut Vec<(AbsEnv, MirExpr)>,
    div_zero_risks: &'a mut Vec<String>,
    struct_checks: &'a mut Vec<StructInitCheck>,
    verdict: &'a mut VerificationVerdict,
    break_env: Option<AbsEnv>,
    continue_env: Option<AbsEnv>,
}

fn join_opt_env(slot: &mut Option<AbsEnv>, env: &AbsEnv) {
    if env.unreachable {
        return;
    }
    match slot {
        Some(prev) => *prev = prev.join(env),
        None => *slot = Some(env.clone()),
    }
}

fn check_variant_non_negative(dec: &MirExpr, env: &AbsEnv) -> TriBool {
    if let MirExpr::Binary(sn_mir::MirBinOp::Sub, a, b) = dec {
        if let (Some(ak), Some(bk)) = (expr_as_key(a), expr_as_key(b)) {
            if let Some(&c) = env.diffs.get(&(bk, ak)) {
                if c <= 0 {
                    return TriBool::Proved;
                }
            }
        }
    }
    check_predicate(
        &MirExpr::Binary(sn_mir::MirBinOp::Ge, Box::new(dec.clone()), Box::new(MirExpr::Int(0))),
        env,
    )
}

fn check_variant_decreases_in_body(dec: &MirExpr, body: &[MirStmt], env: &AbsEnv) -> TriBool {
    match dec {
        MirExpr::Int(_) | MirExpr::Float(_) | MirExpr::Bool(_) => {
            TriBool::Refuted("상수 decreases 변량은 반복해도 감소하지 않습니다.".to_string())
        }
        MirExpr::Var(v) => {
            let dec_kind = stmt_strict_dec_kind(body, v);
            if dec_kind == 1 {
                TriBool::Proved
            } else if dec_kind == 2 {
                // `v = v / k (k >= 2)`는 `v > 0`이 증명된 경우에만 엄격 감소한다 (`0 / 2 == 0` 무한루프 차단).
                let pos = check_predicate(
                    &MirExpr::Binary(
                        sn_mir::MirBinOp::Gt,
                        Box::new(MirExpr::Var(v.clone())),
                        Box::new(MirExpr::Int(0)),
                    ),
                    env,
                );
                match pos {
                    TriBool::Proved => TriBool::Proved,
                    TriBool::Refuted(m) => TriBool::Refuted(format!(
                        "나눗셈 decreases 변량 '{v}'가 0 이하일 수 있습니다: {m}"
                    )),
                    TriBool::Unknown(m) => TriBool::Unknown(format!(
                        "나눗셈 decreases 변량 '{v}'의 양수 조건(`{v} > 0`)이 증명되지 않았습니다: {m}"
                    )),
                }
            } else if stmt_has_strict_inc_only(body, v) {
                TriBool::Refuted(format!("decreases 변량 '{v}'가 루프 본문에서 증가합니다."))
            } else {
                TriBool::Unknown(format!("decreases 변량 '{v}'의 단조 감소를 정적으로 증명할 수 없습니다."))
            }
        }
        MirExpr::Binary(sn_mir::MirBinOp::Sub, a, b) => {
            let a_key = expr_as_key(a);
            let b_key = expr_as_key(b);
            if let Some(ref bk) = b_key {
                let a_unchanged = a_key.as_ref().map(|ak| !stmt_assigns_var(body, ak)).unwrap_or(true);
                if a_unchanged && stmt_has_strict_inc_only(body, bk) {
                    return TriBool::Proved;
                }
                if a_unchanged && stmt_strict_dec_kind(body, bk) == 1 {
                    return TriBool::Refuted(format!("decreases 변량 '- {bk}'가 루프 본문에서 오히려 증가합니다."));
                }
            }
            if let Some(ref ak) = a_key {
                let b_unchanged = b_key.as_ref().map(|bk| !stmt_assigns_var(body, bk)).unwrap_or(true);
                let dk = stmt_strict_dec_kind(body, ak);
                if b_unchanged && dk == 1 {
                    return TriBool::Proved;
                }
                if b_unchanged && dk == 2 {
                    let pos = check_predicate(
                        &MirExpr::Binary(
                            sn_mir::MirBinOp::Gt,
                            Box::new(MirExpr::Var(ak.clone())),
                            Box::new(MirExpr::Int(0)),
                        ),
                        env,
                    );
                    if pos == TriBool::Proved {
                        return TriBool::Proved;
                    }
                }
            }
            TriBool::Unknown("복합 decreases 차분 변량의 단조 감소를 정적으로 확정할 수 없습니다.".to_string())
        }
        _ => TriBool::Unknown("복잡한 decreases 변량의 단조 감소를 정적으로 확정할 수 없습니다.".to_string()),
    }
}

fn stmt_assigns_var(stmts: &[MirStmt], var: &str) -> bool {
    stmts.iter().any(|st| match st {
        MirStmt::Assign { name, .. } => name == var,
        MirStmt::If { then_body, else_body, .. } => {
            stmt_assigns_var(then_body, var) || stmt_assigns_var(else_body, var)
        }
        MirStmt::While { body, .. } | MirStmt::UnsafeBlock(body) => stmt_assigns_var(body, var),
        _ => false,
    })
}

fn stmt_has_strict_inc_only(stmts: &[MirStmt], var: &str) -> bool {
    let mut incs = 0usize;
    for st in stmts {
        match st {
            MirStmt::Assign { name, value } if name == var => {
                let ok = matches!(
                    value,
                    MirExpr::Binary(sn_mir::MirBinOp::Add, l, r)
                        if matches!(l.as_ref(), MirExpr::Var(v) if v == var)
                            && matches!(r.as_ref(), MirExpr::Int(k) if *k > 0)
                );
                if !ok {
                    return false;
                }
                incs += 1;
            }
            MirStmt::UnsafeBlock(body) => {
                if stmt_has_strict_inc_only(body, var) {
                    incs += 1;
                } else if stmt_assigns_var(body, var) {
                    return false;
                }
            }
            MirStmt::If { then_body, else_body, .. } => {
                if stmt_assigns_var(then_body, var) || stmt_assigns_var(else_body, var) {
                    if stmt_has_strict_inc_only(then_body, var)
                        && stmt_has_strict_inc_only(else_body, var)
                    {
                        incs += 1;
                    } else {
                        return false;
                    }
                }
            }
            MirStmt::While { body, .. } if stmt_assigns_var(body, var) => return false,
            _ => {}
        }
    }
    incs >= 1
}

/// 0=감소 미증명, 1=무조건 엄격 뺄셈 감소(`v - k, k>0`), 2=양수 조건 필요 나눗셈 감소(`v / k, k>=2`)
fn stmt_strict_dec_kind(stmts: &[MirStmt], var: &str) -> u8 {
    let mut kind = 0u8;
    for st in stmts {
        match st {
            MirStmt::Assign { name, value } if name == var => {
                let cur = if matches!(
                    value,
                    MirExpr::Binary(sn_mir::MirBinOp::Sub, l, r)
                        if matches!(l.as_ref(), MirExpr::Var(v) if v == var)
                            && matches!(r.as_ref(), MirExpr::Int(k) if *k > 0)
                ) {
                    1u8
                } else if matches!(
                    value,
                    MirExpr::Binary(sn_mir::MirBinOp::Div, l, r)
                        if matches!(l.as_ref(), MirExpr::Var(v) if v == var)
                            && matches!(r.as_ref(), MirExpr::Int(k) if *k >= 2)
                ) {
                    2u8
                } else {
                    return 0;
                };
                kind = if kind == 0 { cur } else if kind == 1 || cur == 1 { 1 } else { 2 };
            }
            MirStmt::UnsafeBlock(body) => {
                let sub = stmt_strict_dec_kind(body, var);
                if sub > 0 {
                    kind = if kind == 0 { sub } else if kind == 1 || sub == 1 { 1 } else { 2 };
                } else if stmt_assigns_var(body, var) {
                    return 0;
                }
            }
            MirStmt::If { then_body, else_body, .. } => {
                if stmt_assigns_var(then_body, var) || stmt_assigns_var(else_body, var) {
                    let kt = stmt_strict_dec_kind(then_body, var);
                    let ke = stmt_strict_dec_kind(else_body, var);
                    if kt > 0 && ke > 0 {
                        let merged = if kt == 2 || ke == 2 { 2 } else { 1 };
                        kind = if kind == 0 { merged } else if kind == 1 || merged == 1 { 1 } else { 2 };
                    } else {
                        return 0;
                    }
                }
            }
            MirStmt::While { body, .. } if stmt_assigns_var(body, var) => return 0,
            _ => {}
        }
    }
    kind
}

fn exec_stmts(stmts: &[MirStmt], env: &mut AbsEnv, ctx: &mut ExecCtx<'_>) {
    for st in stmts {
        if env.unreachable {
            break;
        }
        match st {
            MirStmt::Let { name, value, .. } => {
                if ctx.check_assertions {
                    collect_struct_inits(value, env, ctx.struct_checks);
                }
                let val_iv = eval_interval(value, env, ctx.div_zero_risks);
                env.kill_var(name);
                env.set(name.clone(), val_iv);
                if let Some(src_key) = expr_as_key(value) {
                    env.aliases.insert(name.clone(), src_key);
                }
                bind_expr_relations(env, name, value);
            }
            MirStmt::Assign { name, value } => {
                if ctx.check_assertions {
                    collect_struct_inits(value, env, ctx.struct_checks);
                }
                let prev_iv = env.get(name);
                let val_iv = eval_interval(value, env, ctx.div_zero_risks);
                let is_mono_inc = matches!(
                    value,
                    sn_mir::MirExpr::Binary(sn_mir::MirBinOp::Add, l, r)
                        if matches!(l.as_ref(), sn_mir::MirExpr::Var(v) if v == name)
                            && matches!(r.as_ref(), sn_mir::MirExpr::Int(k) if *k > 0)
                );
                let prev_lower_diffs: Vec<(String, i128)> = if is_mono_inc {
                    // y - name <= c (c <= 0 => name >= y) 보존
                    env.diffs
                        .iter()
                        .filter_map(|((a, b), &c)| {
                            if b == name && a != name && c <= 0 {
                                Some((a.clone(), c))
                            } else {
                                None
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                env.kill_var(name);
                if is_mono_inc {
                    env.set(name.clone(), Interval::range(prev_iv.min, val_iv.max));
                    for (a, c) in prev_lower_diffs {
                        env.add_diff(&a, name, c);
                    }
                } else {
                    env.set(name.clone(), val_iv);
                    bind_expr_relations(env, name, value);
                }
            }
            MirStmt::If { cond, then_body, else_body } => {
                let mut t_env = env.clone();
                let mut e_env = env.clone();
                assume_constraint(&mut t_env, cond, true);
                assume_constraint(&mut e_env, cond, false);
                exec_stmts(then_body, &mut t_env, ctx);
                exec_stmts(else_body, &mut e_env, ctx);
                *env = t_env.join(&e_env);
            }
            MirStmt::While { cond, invariant, body } => {
                let mut loop_env = env.clone();
                if let Some(ref inv) = invariant {
                    assume_constraint(&mut loop_env, inv, true);
                }
                // 자동 단조 루프 불변식:
                // - `while i < n { ... i = i + 1; }` (초기 i <= n) => 불변/종료 상한 `i - n <= 0`
                // - `while i <= n { ... i = i + 1; }` (초기 i <= n + 1) => 불변/종료 상한 `i - n <= 1`
                let mono_bound: Option<(String, String, i128)> = match cond {
                    MirExpr::Binary(op @ (sn_mir::MirBinOp::Lt | sn_mir::MirBinOp::Le), l, r) => {
                        let bound_c: i128 = if *op == sn_mir::MirBinOp::Lt { 0 } else { 1 };
                        match (expr_as_key(l), expr_as_key(r)) {
                            (Some(lk), Some(rk)) if lk != rk => {
                                let init_ok = env
                                    .diffs
                                    .get(&(lk.clone(), rk.clone()))
                                    .map(|&c| c <= bound_c)
                                    .unwrap_or(false)
                                    || env.get(&lk).max <= env.get(&rk).min.saturating_add(bound_c);
                                if init_ok && loop_has_unit_inc_only(body, &lk, &rk) {
                                    Some((lk, rk, bound_c))
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let saved_check = ctx.check_assertions;
                let saved_break = ctx.break_env.take();
                let saved_cont = ctx.continue_env.take();
                let mut acc_break: Option<AbsEnv> = None;

                // 1) 고정점 수렴 패스 (중복 assertion·div0 경고 집계 방지)
                ctx.check_assertions = false;
                let saved_div_len = ctx.div_zero_risks.len();
                for _ in 0..MAX_LOOP_WIDEN_ITERS {
                    let prev = loop_env.clone();
                    let mut body_env = loop_env.clone();
                    assume_constraint(&mut body_env, cond, true);
                    ctx.break_env = None;
                    ctx.continue_env = None;
                    exec_stmts(body, &mut body_env, ctx);
                    ctx.div_zero_risks.truncate(saved_div_len);
                    if let Some(ce) = ctx.continue_env.take() {
                        body_env = body_env.join(&ce);
                    }
                    if let Some(be) = ctx.break_env.take() {
                        join_opt_env(&mut acc_break, &be);
                    }
                    if let Some((ref ik, ref nk, bc)) = mono_bound {
                        body_env.add_diff(ik, nk, bc);
                    }
                    let next = loop_env.join(&body_env);
                    if next.vars == prev.vars && next.diffs == prev.diffs {
                        break;
                    }
                    loop_env = next;
                }

                // 2) 수렴된 루프 환경에서 1회 정밀 검증 (prove, decreases, unsafe, struct invariant)
                ctx.check_assertions = saved_check;
                if saved_check {
                    let mut check_body_env = loop_env.clone();
                    assume_constraint(&mut check_body_env, cond, true);
                    let dec_expr = body.iter().find_map(|s| match s {
                        MirStmt::Decreases(e) => Some(e),
                        _ => None,
                    });
                    if ctx.is_total && dec_expr.is_none() {
                        ctx.verdict.refuted_clauses += 1;
                        ctx.verdict.ok = false;
                        ctx.verdict.issues.push(VerificationIssue {
                            fn_name: ctx.fn_name.to_string(),
                            severity: "error".to_string(),
                            message: "#[total] 함수의 while 루프에는 decreases 종료 변량이 필수입니다.".to_string(),
                        });
                    }
                    if let Some(dec) = dec_expr {
                        let non_neg = check_variant_non_negative(dec, &check_body_env);
                        let dec_ok = check_variant_decreases_in_body(dec, body, &check_body_env);
                        match (non_neg, dec_ok) {
                            (TriBool::Proved, TriBool::Proved) => {
                                ctx.verdict.proved_clauses += 1;
                            }
                            (TriBool::Refuted(m), _) | (_, TriBool::Refuted(m)) => {
                                ctx.verdict.refuted_clauses += 1;
                                ctx.verdict.ok = false;
                                ctx.verdict.issues.push(VerificationIssue {
                                    fn_name: ctx.fn_name.to_string(),
                                    severity: "error".to_string(),
                                    message: format!("루프 decreases 종료 변량 위반: {m}"),
                                });
                            }
                            (TriBool::Unknown(m), _) | (_, TriBool::Unknown(m)) => {
                                handle_unknown(
                                    ctx.fn_name,
                                    &format!("루프 decreases 종료 변량 미확정: {m}"),
                                    ctx.strict,
                                    ctx.verdict,
                                );
                            }
                        }
                    }
                    ctx.break_env = None;
                    ctx.continue_env = None;
                    exec_stmts(body, &mut check_body_env, ctx);
                    if let Some(be) = ctx.break_env.take() {
                        join_opt_env(&mut acc_break, &be);
                    }
                }
                ctx.break_env = saved_break;
                ctx.continue_env = saved_cont;

                assume_constraint(&mut loop_env, cond, false);
                if let Some((ref ik, ref nk, bc)) = mono_bound {
                    loop_env.add_diff(ik, nk, bc);
                }
                if let Some(be) = acc_break {
                    loop_env = loop_env.join(&be);
                }
                *env = loop_env;
            }
            MirStmt::Prove(expr) => {
                if ctx.check_assertions {
                    match check_predicate(expr, env) {
                        TriBool::Proved => {
                            ctx.verdict.proved_clauses += 1;
                        }
                        TriBool::Refuted(reason) => {
                            ctx.verdict.refuted_clauses += 1;
                            ctx.verdict.ok = false;
                            ctx.verdict.issues.push(VerificationIssue {
                                fn_name: ctx.fn_name.to_string(),
                                severity: "error".to_string(),
                                message: format!("prove 단언 위반: {reason}"),
                            });
                        }
                        TriBool::Unknown(reason) => {
                            handle_unknown(
                                ctx.fn_name,
                                &format!("prove 단언 미확정: {reason}"),
                                ctx.strict,
                                ctx.verdict,
                            );
                        }
                    }
                }
                assume_constraint(env, expr, true);
            }
            MirStmt::Decreases(expr) => {
                let _ = eval_interval(expr, env, ctx.div_zero_risks);
            }
            MirStmt::UnsafeBlock(body) => {
                if ctx.check_assertions {
                    let already = ctx.verdict.assumptions.iter().any(|a| {
                        a.kind == AssumptionKind::UnsafeBlock && a.subject == ctx.fn_name
                    });
                    if !already {
                        ctx.verdict.assumptions.push(MirAssumption {
                            kind: AssumptionKind::UnsafeBlock,
                            subject: ctx.fn_name.to_string(),
                            detail: "unsafe 블록 내부의 메모리·ABI 안전성을 수동 가정합니다.".to_string(),
                        });
                    }
                }
                exec_stmts(body, env, ctx);
            }
            MirStmt::Break => {
                join_opt_env(&mut ctx.break_env, env);
                env.unreachable = true;
            }
            MirStmt::Continue => {
                join_opt_env(&mut ctx.continue_env, env);
                env.unreachable = true;
            }
            MirStmt::Return(Some(expr)) => {
                if ctx.check_assertions {
                    collect_struct_inits(expr, env, ctx.struct_checks);
                }
                let _ = eval_interval(expr, env, ctx.div_zero_risks);
                if ctx.check_assertions {
                    ctx.returns.push((env.clone(), expr.clone()));
                }
                env.unreachable = true;
            }
            MirStmt::Return(None) => {
                env.unreachable = true;
            }
            MirStmt::ExprStmt(expr) => {
                if ctx.check_assertions {
                    collect_struct_inits(expr, env, ctx.struct_checks);
                }
                let _ = eval_interval(expr, env, ctx.div_zero_risks);
            }
        }
    }
}

fn loop_has_unit_inc_only(stmts: &[MirStmt], idx: &str, bound: &str) -> bool {
    let mut incs = 0usize;
    for st in stmts {
        match st {
            MirStmt::Assign { name, value } if name == bound => return false,
            MirStmt::Assign { name, value } if name == idx => {
                let ok = matches!(
                    value,
                    MirExpr::Binary(sn_mir::MirBinOp::Add, l, r)
                        if matches!(l.as_ref(), MirExpr::Var(v) if v == idx)
                            && matches!(r.as_ref(), MirExpr::Int(1))
                );
                if !ok {
                    return false;
                }
                incs += 1;
            }
            MirStmt::If { then_body, else_body, .. } => {
                if !then_body.is_empty() || !else_body.is_empty() {
                    return false;
                }
            }
            MirStmt::While { .. } => return false,
            _ => {}
        }
    }
    incs == 1
}

fn collect_struct_inits(
    expr: &MirExpr,
    env: &AbsEnv,
    out: &mut Vec<StructInitCheck>,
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

    #[test]
    fn proves_relational_clamp_and_min_max() {
        let f = MirFunction {
            name: "clamp_quota".into(),
            is_pub: true,
            params: vec![
                MirParam { name: "used".into(), ty: MirType::I64 },
                MirParam { name: "limit".into(), ty: MirType::I64 },
            ],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![MirExpr::Binary(
                MirBinOp::Ge,
                Box::new(MirExpr::Var("limit".into())),
                Box::new(MirExpr::Int(0)),
            )],
            ensures: vec![MirContractClause {
                kind: MirContractKind::Ensures { ok_binder: None },
                expr: MirExpr::Binary(
                    MirBinOp::And,
                    Box::new(MirExpr::Binary(
                        MirBinOp::Ge,
                        Box::new(MirExpr::Var("result".into())),
                        Box::new(MirExpr::Int(0)),
                    )),
                    Box::new(MirExpr::Binary(
                        MirBinOp::Le,
                        Box::new(MirExpr::Var("result".into())),
                        Box::new(MirExpr::Var("limit".into())),
                    )),
                ),
            }],
            body: vec![MirStmt::Return(Some(MirExpr::Call(
                "clamp".into(),
                vec![
                    MirExpr::Var("used".into()),
                    MirExpr::Int(0),
                    MirExpr::Var("limit".into()),
                ],
            )))],
            transport: MirTransport::Wasm,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let m = MirModule {
            name: "rel".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![f],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        };
        let v = verify_module(&m, true);
        assert!(v.ok, "관계형 clamp 계약 증명 실패: {:?}", v.issues);
        assert_eq!(v.proved_clauses, 1);
    }

    #[test]
    fn proves_monotonic_while_loop_invariant() {
        let f = MirFunction {
            name: "count_to_n".into(),
            is_pub: true,
            params: vec![MirParam { name: "n".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![MirExpr::Binary(
                MirBinOp::Ge,
                Box::new(MirExpr::Var("n".into())),
                Box::new(MirExpr::Int(0)),
            )],
            ensures: vec![MirContractClause {
                kind: MirContractKind::Ensures { ok_binder: None },
                expr: MirExpr::Binary(
                    MirBinOp::Eq,
                    Box::new(MirExpr::Var("result".into())),
                    Box::new(MirExpr::Var("n".into())),
                ),
            }],
            body: vec![
                MirStmt::Let {
                    name: "i".into(),
                    mutable: true,
                    ty: Some(MirType::I64),
                    value: MirExpr::Int(0),
                },
                MirStmt::While {
                    cond: MirExpr::Binary(
                        MirBinOp::Lt,
                        Box::new(MirExpr::Var("i".into())),
                        Box::new(MirExpr::Var("n".into())),
                    ),
                    invariant: None,
                    body: vec![MirStmt::Assign {
                        name: "i".into(),
                        value: MirExpr::Binary(
                            MirBinOp::Add,
                            Box::new(MirExpr::Var("i".into())),
                            Box::new(MirExpr::Int(1)),
                        ),
                    }],
                },
                MirStmt::Return(Some(MirExpr::Var("i".into()))),
            ],
            transport: MirTransport::Wasm,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let m = MirModule {
            name: "loop_inv".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![f],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        };
        let v = verify_module(&m, true);
        assert!(v.ok, "단조 while 루프 불변식 증명 실패: {:?}", v.issues);
        assert_eq!(v.proved_clauses, 1);
    }

    #[test]
    fn does_not_falsely_prove_after_le_loop() {
        // while i <= n { i = i + 1; } 종료 후 실제 i == n + 1 이므로 거짓 계약 `result <= n`을 반드시 거부해야 함
        let f = MirFunction {
            name: "le_loop_soundness".into(),
            is_pub: true,
            params: vec![MirParam { name: "n".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![MirExpr::Binary(
                MirBinOp::Ge,
                Box::new(MirExpr::Var("n".into())),
                Box::new(MirExpr::Int(0)),
            )],
            ensures: vec![MirContractClause {
                kind: MirContractKind::Ensures { ok_binder: None },
                expr: MirExpr::Binary(
                    MirBinOp::Le,
                    Box::new(MirExpr::Var("result".into())),
                    Box::new(MirExpr::Var("n".into())),
                ),
            }],
            body: vec![
                MirStmt::Let {
                    name: "i".into(),
                    mutable: true,
                    ty: Some(MirType::I64),
                    value: MirExpr::Int(0),
                },
                MirStmt::While {
                    cond: MirExpr::Binary(
                        MirBinOp::Le,
                        Box::new(MirExpr::Var("i".into())),
                        Box::new(MirExpr::Var("n".into())),
                    ),
                    invariant: None,
                    body: vec![MirStmt::Assign {
                        name: "i".into(),
                        value: MirExpr::Binary(
                            MirBinOp::Add,
                            Box::new(MirExpr::Var("i".into())),
                            Box::new(MirExpr::Int(1)),
                        ),
                    }],
                },
                MirStmt::Return(Some(MirExpr::Var("i".into()))),
            ],
            transport: MirTransport::Wasm,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let m = MirModule {
            name: "le_sound".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![f],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        };
        let v = verify_module(&m, true);
        assert!(!v.ok, "while i <= n 이후 거짓 계약 result <= n 이 통과해서는 안 됨");
        assert_eq!(v.refuted_clauses, 1);
    }

    #[test]
    fn detects_signed_division_overflow_min_div_neg1() {
        let f = MirFunction {
            name: "div_neg1".into(),
            is_pub: true,
            params: vec![MirParam { name: "x".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Div,
                Box::new(MirExpr::Var("x".into())),
                Box::new(MirExpr::Int(-1)),
            )))],
            transport: MirTransport::Wasm,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let m = MirModule {
            name: "div_ovf".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![f],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        };
        let v = verify_module(&m, true);
        assert!(!v.ok, "i64::MIN / -1 나눗셈 오버플로우 위험이 감지되어야 함");
    }
}
