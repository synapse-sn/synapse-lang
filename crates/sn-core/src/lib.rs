//! `sn-core`: 캐시·파서·백엔드를 일절 링크하지 않는 초소형 TCB 독립 검증 커널 (Rattle `antt-core` 계보)

use sn_mir::{deserialize_mir, escape_json, sha256_hex, MirAssumption};
use sn_verify::{verify_module_with_options, VerificationIssue};

#[derive(Debug, Clone)]
pub struct CoreVerdict {
    pub ok: bool,
    pub module_name: String,
    pub module_sha256: String,
    pub verdict_sha256: String,
    pub proved_clauses: usize,
    pub refuted_clauses: usize,
    pub unknown_clauses: usize,
    pub assumptions: Vec<MirAssumption>,
    pub issues: Vec<VerificationIssue>,
    pub assumptions_json: String,
}

/// `.snmir` 텍스트를 캐시 없이 처음부터 역직렬화·무결성 해시 대조·재검증하고 가정 목록 JSON을 생성한다.
pub fn recheck_mir_text(mir_text: &str, strict: bool) -> Result<CoreVerdict, String> {
    recheck_mir_text_with_options(mir_text, strict, strict)
}

/// `forbid_unsafe`를 별도로 지정하는 `.snmir` 재검증 진입점 (`strict`이면 자동 활성화).
pub fn recheck_mir_text_with_options(
    mir_text: &str,
    strict: bool,
    forbid_unsafe: bool,
) -> Result<CoreVerdict, String> {
    let module = deserialize_mir(mir_text)?;
    let verify = verify_module_with_options(&module, strict, strict || forbid_unsafe);
    let status = if verify.ok { "PASSED" } else { "REFUSED" };

    let digest_input = format!(
        "status={status}\nstrict={strict}\nmodule={}\nsha={}\nproved={}\nrefuted={}\nunknown={}\nassumptions={}",
        module.name,
        module.module_sha256,
        verify.proved_clauses,
        verify.refuted_clauses,
        verify.unknown_clauses,
        verify.assumptions.len()
    );
    let verdict_sha256 = sha256_hex(digest_input.as_bytes());
    let assumptions_json = format_assumptions_json(
        &module.name,
        strict,
        status,
        &module.module_sha256,
        &verdict_sha256,
        &verify.assumptions,
    );

    Ok(CoreVerdict {
        ok: verify.ok,
        module_name: module.name,
        module_sha256: module.module_sha256,
        verdict_sha256,
        proved_clauses: verify.proved_clauses,
        refuted_clauses: verify.refuted_clauses,
        unknown_clauses: verify.unknown_clauses,
        assumptions: verify.assumptions,
        issues: verify.issues,
        assumptions_json,
    })
}

pub fn format_assumptions_json(
    module_name: &str,
    strict: bool,
    status: &str,
    module_sha256: &str,
    verdict_sha256: &str,
    assumptions: &[MirAssumption],
) -> String {
    let mut items = Vec::with_capacity(assumptions.len());
    for a in assumptions {
        items.push(format!(
            "    {{\"kind\":\"{}\",\"subject\":\"{}\",\"detail\":\"{}\"}}",
            escape_json(a.kind.as_str()),
            escape_json(&a.subject),
            escape_json(&a.detail)
        ));
    }
    let body = if items.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{}\n  ]", items.join(",\n"))
    };
    format!(
        "{{\n  \"formatVersion\": 1,\n  \"module\": \"{}\",\n  \"strict\": {},\n  \"status\": \"{}\",\n  \"moduleSha256\": \"{}\",\n  \"verdictSha256\": \"{}\",\n  \"assumptionCount\": {},\n  \"assumptions\": {}\n}}\n",
        escape_json(module_name),
        strict,
        status,
        escape_json(module_sha256),
        escape_json(verdict_sha256),
        assumptions.len(),
        body
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sn_mir::{
        serialize_mir, AssumptionKind, EffectKind, MirBinOp, MirContractClause, MirContractKind,
        MirExpr, MirFunction, MirModule, MirParam, MirStmt, MirTransport, MirType,
    };

    fn base_module(func: MirFunction, assumptions: Vec<MirAssumption>) -> MirModule {
        MirModule {
            name: "core_test".to_string(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![func],
            invariants: vec![],
            wires: vec![],
            assumptions,
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        }
    }

    fn valid_fn() -> MirFunction {
        MirFunction {
            name: "clamp_add".to_string(),
            is_pub: true,
            params: vec![MirParam {
                name: "x".to_string(),
                ty: MirType::I32,
            }],
            ret_type: MirType::I32,
            effects: vec![EffectKind::Pure],
            requires: vec![MirExpr::Binary(
                MirBinOp::And,
                Box::new(MirExpr::Binary(
                    MirBinOp::Ge,
                    Box::new(MirExpr::Var("x".into())),
                    Box::new(MirExpr::Int(0)),
                )),
                Box::new(MirExpr::Binary(
                    MirBinOp::Le,
                    Box::new(MirExpr::Var("x".into())),
                    Box::new(MirExpr::Int(50)),
                )),
            )],
            ensures: vec![MirContractClause {
                kind: MirContractKind::Ensures { ok_binder: None },
                expr: MirExpr::Binary(
                    MirBinOp::Le,
                    Box::new(MirExpr::Var("result".into())),
                    Box::new(MirExpr::Int(60)),
                ),
            }],
            body: vec![MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Add,
                Box::new(MirExpr::Var("x".into())),
                Box::new(MirExpr::Int(10)),
            )))],
            transport: MirTransport::Wasm,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        }
    }

    #[test]
    fn recheck_valid_mir_passes() {
        let (mir_text, _) = serialize_mir(&base_module(valid_fn(), vec![]));
        let v = recheck_mir_text(&mir_text, true).expect("정상 MIR 재검증 성공해야 함");
        assert!(v.ok);
        assert_eq!(v.proved_clauses, 1);
        assert!(v.assumptions.is_empty());
        assert!(v.assumptions_json.contains("\"status\": \"PASSED\""));
    }

    #[test]
    fn recheck_tampered_mir_rejected() {
        let (mir_text, _) = serialize_mir(&base_module(valid_fn(), vec![]));
        let tampered = mir_text.replace("clamp_add", "clamp_bad");
        let err = recheck_mir_text(&tampered, true).expect_err("변조 MIR 거부 필수");
        assert!(err.contains("해시 불일치"), "예상 에러 메시지 아님: {err}");
    }

    #[test]
    fn recheck_false_contract_refused() {
        let mut f = valid_fn();
        f.ensures = vec![MirContractClause {
            kind: MirContractKind::Ensures { ok_binder: None },
            expr: MirExpr::Binary(
                MirBinOp::Le,
                Box::new(MirExpr::Var("result".into())),
                Box::new(MirExpr::Int(5)),
            ),
        }];
        let (mir_text, _) = serialize_mir(&base_module(f, vec![]));
        let v = recheck_mir_text(&mir_text, true).expect("역직렬화는 성공해야 함");
        assert!(!v.ok);
        assert_eq!(v.refuted_clauses, 1);
        assert!(v.assumptions_json.contains("\"status\": \"REFUSED\""));
    }

    #[test]
    fn recheck_ffi_axiom_rejected_in_strict_mode() {
        let asm = vec![MirAssumption {
            kind: AssumptionKind::FfiAxiom,
            subject: "ext_fn".to_string(),
            detail: "외부 DLL 가정".to_string(),
        }];
        let (mir_text, _) = serialize_mir(&base_module(valid_fn(), asm));
        let v_lenient = recheck_mir_text(&mir_text, false).expect("비엄격 재검증 성공");
        assert!(v_lenient.ok);
        let v_strict = recheck_mir_text(&mir_text, true).expect("엄격 재검증 성공");
        assert!(!v_strict.ok, "strict 모드에서는 FfiAxiom이 거부되어야 함");
    }

    #[test]
    fn recheck_v2_prove_decreases_and_unsafe_block() {
        let mut f = valid_fn();
        f.body = vec![
            MirStmt::Prove(MirExpr::Binary(
                MirBinOp::Ge,
                Box::new(MirExpr::Var("x".into())),
                Box::new(MirExpr::Int(0)),
            )),
            MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Add,
                Box::new(MirExpr::Var("x".into())),
                Box::new(MirExpr::Int(10)),
            ))),
        ];
        let (mir_v2, _) = serialize_mir(&base_module(f, vec![]));
        assert!(mir_v2.starts_with("SNMIR\t2\t"));
        let ok_v = recheck_mir_text(&mir_v2, true).expect("v2 prove 통과");
        assert!(ok_v.ok && ok_v.proved_clauses >= 2);

        let mut uf = valid_fn();
        uf.body = vec![
            MirStmt::UnsafeBlock(vec![MirStmt::ExprStmt(MirExpr::Int(1))]),
            MirStmt::Return(Some(MirExpr::Var("x".into()))),
        ];
        let (mir_uns, _) = serialize_mir(&base_module(uf, vec![]));
        assert!(recheck_mir_text_with_options(&mir_uns, false, false).unwrap().ok);
        assert!(!recheck_mir_text_with_options(&mir_uns, false, true).unwrap().ok);
        assert!(!recheck_mir_text(&mir_uns, true).unwrap().ok);
    }

    #[test]
    fn recheck_v2_total_requires_decreases() {
        let total_fn = MirFunction {
            name: "sum_total".into(),
            is_pub: true,
            params: vec![MirParam { name: "n".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(0)))],
            ensures: vec![MirContractClause { kind: MirContractKind::Total, expr: MirExpr::Bool(true) }],
            body: vec![
                MirStmt::Let { name: "i".into(), mutable: true, ty: Some(MirType::I64), value: MirExpr::Int(0) },
                MirStmt::While {
                    cond: MirExpr::Binary(MirBinOp::Lt, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Var("n".into()))),
                    invariant: None,
                    body: vec![
                        MirStmt::Decreases(MirExpr::Binary(MirBinOp::Sub, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Var("i".into())))),
                        MirStmt::Assign { name: "i".into(), value: MirExpr::Binary(MirBinOp::Add, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Int(1))) },
                    ],
                },
                MirStmt::Return(Some(MirExpr::Var("i".into()))),
            ],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let (mir_ok, _) = serialize_mir(&base_module(total_fn.clone(), vec![]));
        assert!(recheck_mir_text(&mir_ok, true).unwrap().ok);

        let mut bad = total_fn;
        if let MirStmt::While { ref mut body, .. } = bad.body[1] {
            body.remove(0);
        }
        let (mir_bad, _) = serialize_mir(&base_module(bad, vec![]));
        assert!(!recheck_mir_text(&mir_bad, true).unwrap().ok);
    }
}
