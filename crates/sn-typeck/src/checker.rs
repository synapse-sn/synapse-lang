//! Synapse Lang 타입 · CaMeL Taint · Secret · Capability Effect 정적 검사 및 SN-MIR Lowering

use std::collections::{HashMap, HashSet};

use sn_mir::{
    serialize_mir, sha256_hex, AssumptionKind, EffectKind, MirAssumption, MirBinOp,
    MirContractClause, MirContractKind, MirExpr, MirFunction, MirInvariant, MirModule, MirParam,
    MirPolicy, MirStmt, MirStruct, MirTransport, MirType, MirUnaryOp, MirWire,
};
use sn_syntax::{
    BinOp, Expr, FnDecl, Program, Span, Stmt, Transport, TypeExpr, UnaryOp,
};

use crate::config::{SECRET_OUTPUT_SINKS, TAINTED_SENSITIVE_SINKS, WIRE_SENSITIVE_PREFIXES};
use crate::opaque_cache::{
    compute_fn_body_sha256, compute_fn_interface_sha256, compute_program_interface_sha256,
};

#[derive(Debug, Clone)]
pub struct TypeError {
    pub code: String,
    pub message: String,
    pub span: Span,
}

impl TypeError {
    pub fn new(code: impl Into<String>, message: impl Into<String>, span: Span) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            span,
        }
    }
}

impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}][{}:{}] {}", self.code, self.span.line, self.span.col, self.message)
    }
}

struct FnSigInfo {
    params: Vec<MirType>,
    ret_type: MirType,
    effects: HashSet<EffectKind>,
}

/// AST를 타입/Taint/Secret/Effect 정적 검증하고 `MirModule`로 변환한다.
pub fn check_and_lower(module_name: &str, source: &str, prog: &Program) -> Result<MirModule, Vec<TypeError>> {
    let mut errors = Vec::new();
    let mut struct_defs: HashMap<String, HashMap<String, MirType>> = HashMap::new();
    let mut policy_map: HashMap<String, &sn_syntax::PolicyDecl> = HashMap::new();
    let mut fn_sigs: HashMap<String, FnSigInfo> = HashMap::new();

    for p in &prog.policies {
        policy_map.insert(p.name.clone(), p);
    }

    for s in &prog.structs {
        let mut fields = HashMap::new();
        for (fname, fty) in &s.fields {
            match convert_type(fty, s.span) {
                Ok(t) => {
                    fields.insert(fname.clone(), t);
                }
                Err(e) => errors.push(e),
            }
        }
        struct_defs.insert(s.name.clone(), fields);
    }

    // 내장 기본 함수 시그니처 등록
    fn_sigs.insert(
        "sanitize_i32".to_string(),
        FnSigInfo {
            params: vec![MirType::Tainted(Box::new(MirType::I32)), MirType::I32, MirType::I32],
            ret_type: MirType::Result(Box::new(MirType::I32), Box::new(MirType::Str)),
            effects: [EffectKind::Pure].into_iter().collect(),
        },
    );
    fn_sigs.insert(
        "clamp".to_string(),
        FnSigInfo {
            params: vec![MirType::I32, MirType::I32, MirType::I32],
            ret_type: MirType::I32,
            effects: [EffectKind::Pure].into_iter().collect(),
        },
    );
    fn_sigs.insert(
        "print_i64".to_string(),
        FnSigInfo {
            params: vec![MirType::I64],
            ret_type: MirType::I32,
            effects: [EffectKind::Io].into_iter().collect(),
        },
    );
    fn_sigs.insert(
        "print_i32".to_string(),
        FnSigInfo {
            params: vec![MirType::I32],
            ret_type: MirType::I32,
            effects: [EffectKind::Io].into_iter().collect(),
        },
    );
    fn_sigs.insert(
        "abs".to_string(),
        FnSigInfo {
            params: vec![MirType::I32],
            ret_type: MirType::I32,
            effects: [EffectKind::Pure].into_iter().collect(),
        },
    );
    fn_sigs.insert(
        "min".to_string(),
        FnSigInfo {
            params: vec![MirType::I32, MirType::I32],
            ret_type: MirType::I32,
            effects: [EffectKind::Pure].into_iter().collect(),
        },
    );
    fn_sigs.insert(
        "max".to_string(),
        FnSigInfo {
            params: vec![MirType::I32, MirType::I32],
            ret_type: MirType::I32,
            effects: [EffectKind::Pure].into_iter().collect(),
        },
    );
    // 시스템·메모리·비트·파일·CLI 내장 함수 (원시 메모리는 별도 `mem` 효과 강제)
    for (name, params, ret, eff) in [
        ("mem_alloc", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("mem_free", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("f64_from_i64", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_to_i64", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_sqrt", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_add", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_sub", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_mul", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_div", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_lt", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_eq", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("mem_get_u8", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("mem_set_u8", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("mem_get_i64", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("mem_set_i64", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("bit_and", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("bit_or", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("bit_xor", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("shl", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("shr", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("fs_read_bytes", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::FsRead),
        ("fs_write_bytes", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::FsWrite),
        ("cli_arg_copy", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Io),
        ("sys_write_buf", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Io),
        ("sys_read_stdin", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Io),
        ("fs_mkdir", vec![MirType::I64], MirType::I64, EffectKind::FsWrite),
        ("fs_remove", vec![MirType::I64], MirType::I64, EffectKind::FsWrite),
        ("fs_rename", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::FsWrite),
        ("proc_run", vec![MirType::I64], MirType::I64, EffectKind::Shell),
        ("sys_time_ms", vec![], MirType::I64, EffectKind::Io),
        ("dll_open", vec![MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_sym", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call0", vec![MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call1", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call2", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call3", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call4", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call5", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call6", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call7", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call8", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call9", vec![MirType::I64; 10], MirType::I64, EffectKind::Ffi),
        ("dll_call10", vec![MirType::I64; 11], MirType::I64, EffectKind::Ffi),
        ("dll_call11", vec![MirType::I64; 12], MirType::I64, EffectKind::Ffi),
        ("dll_call12", vec![MirType::I64; 13], MirType::I64, EffectKind::Ffi),
        ("dll_call_f64_1", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call_f64_2", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call_f64_3", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("dll_call_f64_4", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Ffi),
        ("fn_addr", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("f32_from_f64", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("f32_to_f64", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_fma", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("f64_fnma", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("sar", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("mem_get_f64", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("mem_set_f64", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("atomic_load", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("atomic_store", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("atomic_add", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("atomic_cas", vec![MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("island_new", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("island_alloc", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Mem),
        ("island_free", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("freeze", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("island_share_release", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("assert", vec![MirType::Bool], MirType::Void, EffectKind::Pure),
        ("panic", vec![MirType::Str], MirType::Void, EffectKind::Pure),
        ("move", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("str_from_i64", vec![MirType::I64], MirType::I64, EffectKind::Mem),
        ("pack_u8_4", vec![MirType::I64, MirType::I64, MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("pack_u32_2", vec![MirType::I64, MirType::I64], MirType::I64, EffectKind::Pure),
        ("unpack_lo32", vec![MirType::I64], MirType::I64, EffectKind::Pure),
        ("unpack_hi32", vec![MirType::I64], MirType::I64, EffectKind::Pure),
    ] {
        fn_sigs.insert(
            name.to_string(),
            FnSigInfo {
                params,
                ret_type: ret,
                effects: [eff].into_iter().collect(),
            },
        );
    }

    // 사용자 함수 시그니처 사전 수집
    for f in &prog.functions {
        let mut ps = Vec::new();
        for p in &f.params {
            match convert_type(&p.ty, p.span) {
                Ok(t) => ps.push(t),
                Err(e) => errors.push(e),
            }
        }
        let ret_type = convert_type(&f.ret_type, f.span).unwrap_or_else(|e| {
            errors.push(e);
            MirType::Void
        });
        let effects = resolve_effects(f, &mut errors);
        fn_sigs.insert(
            f.name.clone(),
            FnSigInfo {
                params: ps,
                ret_type,
                effects,
            },
        );
    }

    // 1) v1/v2 `wire` 정적 CaMeL Taint 검사
    for w in &prog.wires {
        if w.taint_level == "untrusted" {
            let has_sanitizer = w.sanitize_fn.is_some() || w.map_fn.is_some();
            let sink_is_sensitive = WIRE_SENSITIVE_PREFIXES
                .iter()
                .any(|pref| w.to_topic.starts_with(pref));
            let policy_denies_sink = w
                .guard_policy
                .as_ref()
                .and_then(|pn| policy_map.get(pn))
                .map(|pol| {
                    let sink_cap = w.to_topic.split(':').next().unwrap_or("");
                    pol.taint_denies.iter().any(|(lvl, caps)| {
                        lvl == "untrusted" && caps.iter().any(|c| c == sink_cap || c == "native_ffi")
                    })
                })
                .unwrap_or(false);

            if !has_sanitizer && (sink_is_sensitive || policy_denies_sink) {
                errors.push(TypeError::new(
                    "TAINT_VIOLATION",
                    format!(
                        "와이어 '{}'에서 untrusted 입력이 sanitize/map 없이 민감 싱크 '{}'로 흐를 수 없습니다.",
                        w.name, w.to_topic
                    ),
                    w.span,
                ));
            }
        }
    }

    // 2) 함수 본문 타입 · Taint · Secret · Effect 검사
    let mut mir_functions = Vec::new();
    let mut assumptions = Vec::new();

    for f in &prog.functions {
        if let Transport::Ffi(ref lib) = f.transport {
            assumptions.push(MirAssumption {
                kind: AssumptionKind::FfiAxiom,
                subject: f.name.clone(),
                detail: format!("외부 FFI 라이브러리 '{lib}'의 계약을 공리로 신뢰합니다."),
            });
        }

        let sig = fn_sigs.get(&f.name).expect("함수 시그니처 필수");
        let mut env: HashMap<String, (MirType, bool)> = HashMap::new();
        let mut mir_params = Vec::new();
        for (p, pty) in f.params.iter().zip(sig.params.iter()) {
            env.insert(p.name.clone(), (pty.clone(), false));
            mir_params.push(MirParam {
                name: p.name.clone(),
                ty: pty.clone(),
            });
        }

        let mut checker = BodyChecker {
            fn_name: &f.name,
            fn_effects: &sig.effects,
            fn_ret: &sig.ret_type,
            fn_sigs: &fn_sigs,
            struct_defs: &struct_defs,
            assumptions: &mut assumptions,
            errors: &mut errors,
        };
        for st in &f.body {
            checker.check_stmt(st, &mut env);
        }

        let mir_effects: Vec<EffectKind> = {
            let mut v: Vec<EffectKind> = sig.effects.iter().copied().collect();
            v.sort();
            v
        };
        let mir_transport = match &f.transport {
            Transport::Normal => MirTransport::Normal,
            Transport::Wasm => MirTransport::Wasm,
            Transport::Ffi(lib) => MirTransport::Ffi(lib.clone()),
            Transport::Bus(t) => MirTransport::Bus(t.clone()),
        };

        let mut mir_ensures: Vec<MirContractClause> = f
            .ensures
            .iter()
            .map(|ec| MirContractClause {
                kind: MirContractKind::Ensures {
                    ok_binder: ec.ok_binder.clone(),
                },
                expr: lower_expr_typed(&ec.expr, &env, &fn_sigs, &struct_defs),
            })
            .collect();
        if f.is_total {
            mir_ensures.push(MirContractClause {
                kind: MirContractKind::Total,
                expr: MirExpr::Bool(true),
            });
        }

        mir_functions.push(MirFunction {
            name: f.name.clone(),
            is_pub: f.is_pub,
            params: mir_params,
            ret_type: sig.ret_type.clone(),
            effects: mir_effects,
            requires: f
                .requires
                .iter()
                .map(|r| lower_expr_typed(r, &env, &fn_sigs, &struct_defs))
                .collect(),
            ensures: mir_ensures,
            body: f
                .body
                .iter()
                .map(|st| lower_stmt_typed(st, &env, &fn_sigs, &struct_defs))
                .collect(),
            transport: mir_transport,
            interface_sha256: compute_fn_interface_sha256(f),
            body_sha256: compute_fn_body_sha256(f),
        });
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let mut module = MirModule {
        name: module_name.to_string(),
        uses: prog.uses.clone(),
        policies: prog
            .policies
            .iter()
            .map(|p| MirPolicy {
                name: p.name.clone(),
                taint_denies: p.taint_denies.clone(),
                allowed_caps: p.allowed_caps.clone(),
                denied_caps: p.denied_caps.clone(),
                quotas: p.quotas.clone(),
            })
            .collect(),
        structs: prog
            .structs
            .iter()
            .map(|s| MirStruct {
                name: s.name.clone(),
                is_pub: s.is_pub,
                fields: s
                    .fields
                    .iter()
                    .map(|(n, t)| (n.clone(), MirType::parse_sig(&t.to_sig()).unwrap_or(MirType::I32)))
                    .collect(),
                invariant: s.invariant.as_ref().map(lower_expr),
            })
            .collect(),
        functions: mir_functions,
        invariants: prog
            .invariants
            .iter()
            .map(|inv| MirInvariant {
                name: inv.name.clone(),
                cause: inv.cause.clone(),
                require_expr: lower_expr(&inv.require_expr),
                effect: inv.effect.clone(),
                severity: inv.severity.clone(),
            })
            .collect(),
        wires: prog
            .wires
            .iter()
            .map(|w| MirWire {
                name: w.name.clone(),
                from_topic: w.from_topic.clone(),
                taint_level: w.taint_level.clone(),
                guard_policy: w.guard_policy.clone(),
                sanitize_fn: w.sanitize_fn.clone(),
                map_fn: w.map_fn.clone(),
                check_inv: w.check_inv.clone(),
                to_topic: w.to_topic.clone(),
                on_error: w.on_error.clone(),
            })
            .collect(),
        assumptions,
        interface_sha256: compute_program_interface_sha256(prog),
        body_sha256: sha256_hex(source.as_bytes()),
        module_sha256: String::new(),
    };
    let (_, hash) = serialize_mir(&module);
    module.module_sha256 = hash;
    Ok(module)
}

fn convert_type(te: &TypeExpr, span: Span) -> Result<MirType, TypeError> {
    MirType::parse_sig(&te.to_sig())
        .map_err(|msg| TypeError::new("SN-TYPE-001", msg, span))
}

fn resolve_effects(f: &FnDecl, errors: &mut Vec<TypeError>) -> HashSet<EffectKind> {
    let mut set = HashSet::new();
    if let Some(ref effs) = f.effects {
        for e in effs {
            match EffectKind::from_name(e) {
                Some(kind) => {
                    set.insert(kind);
                }
                None => errors.push(TypeError::new(
                    "SN-EFF-000",
                    format!("알 수 없는 capability effect '{e}'입니다."),
                    f.span,
                )),
            }
        }
    } else if matches!(f.transport, Transport::Ffi(_)) {
        set.insert(EffectKind::Ffi);
    } else {
        set.insert(EffectKind::Pure);
    }
    if set.is_empty() {
        set.insert(EffectKind::Pure);
    }
    set
}

struct BodyChecker<'a> {
    fn_name: &'a str,
    fn_effects: &'a HashSet<EffectKind>,
    fn_ret: &'a MirType,
    fn_sigs: &'a HashMap<String, FnSigInfo>,
    struct_defs: &'a HashMap<String, HashMap<String, MirType>>,
    assumptions: &'a mut Vec<MirAssumption>,
    errors: &'a mut Vec<TypeError>,
}

impl<'a> BodyChecker<'a> {
    fn check_stmt(&mut self, st: &Stmt, env: &mut HashMap<String, (MirType, bool)>) {
        match st {
            Stmt::Let { name, mutable, ty, value, span } => {
                let inferred = self.check_expr(value, env);
                let final_ty = if let Some(annot) = ty {
                    match convert_type(annot, *span) {
                        Ok(t) => {
                            self.check_assignable(&inferred, &t, *span, &format!("변수 '{name}'"));
                            t
                        }
                        Err(e) => {
                            self.errors.push(e);
                            inferred
                        }
                    }
                } else {
                    inferred
                };
                env.insert(name.clone(), (final_ty, *mutable));
            }
            Stmt::Assign { name, value, span } => {
                let rhs = self.check_expr(value, env);
                if let Some((dst, is_mut)) = env.get(name).cloned() {
                    if !is_mut {
                        self.errors.push(TypeError::new(
                            "SN-MUT-001",
                            format!("불변 변수 '{name}'에 재대입할 수 없습니다. 'let mut {name}'으로 선언하세요."),
                            *span,
                        ));
                    }
                    self.check_assignable(&rhs, &dst, *span, &format!("변수 '{name}' 대입"));
                } else {
                    self.errors.push(TypeError::new(
                        "SN-TYPE-002",
                        format!("선언되지 않은 변수 '{name}'에 대입할 수 없습니다."),
                        *span,
                    ));
                }
            }
            Stmt::If { cond, then_body, else_body, span } => {
                let cond_ty = self.check_expr(cond, env);
                if cond_ty.is_secret() {
                    self.errors.push(TypeError::new(
                        "SN-SECRET-002",
                        format!(
                            "비밀 타입 '{}'을 if 분기 조건에 사용할 수 없습니다 (타이밍 사이드채널 E88).",
                            cond_ty.to_sig()
                        ),
                        *span,
                    ));
                }
                let mut t_env = env.clone();
                for s in then_body {
                    self.check_stmt(s, &mut t_env);
                }
                let mut e_env = env.clone();
                for s in else_body {
                    self.check_stmt(s, &mut e_env);
                }
            }
            Stmt::While { cond, invariant, body, span } => {
                let cond_ty = self.check_expr(cond, env);
                if cond_ty.is_secret() {
                    self.errors.push(TypeError::new(
                        "SN-SECRET-002",
                        format!(
                            "비밀 타입 '{}'을 while 반복 조건에 사용할 수 없습니다 (타이밍 사이드채널 E88).",
                            cond_ty.to_sig()
                        ),
                        *span,
                    ));
                }
                if let Some(inv) = invariant {
                    self.check_expr(inv, env);
                }
                let mut b_env = env.clone();
                for s in body {
                    self.check_stmt(s, &mut b_env);
                }
            }
            Stmt::Prove { expr, .. } | Stmt::Decreases { expr, .. } => {
                self.check_expr(expr, env);
            }
            Stmt::UnsafeBlock { body, .. } => {
                self.assumptions.push(MirAssumption {
                    kind: AssumptionKind::UnsafeBlock,
                    subject: self.fn_name.to_string(),
                    detail: "unsafe 블록 내부의 메모리·ABI 안전성을 수동 가정합니다.".to_string(),
                });
                let mut u_env = env.clone();
                for s in body {
                    self.check_stmt(s, &mut u_env);
                }
            }
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
            Stmt::Return { value: Some(expr), span } => {
                let got = self.check_expr(expr, env);
                let expected = self.fn_ret.clone();
                self.check_assignable(&got, &expected, *span, &format!("함수 '{}' 반환값", self.fn_name));
            }
            Stmt::Return { value: None, .. } => {}
            Stmt::ExprStmt { expr, .. } => {
                self.check_expr(expr, env);
            }
        }
    }

    fn check_assignable(&mut self, got: &MirType, expected: &MirType, span: Span, ctx: &str) {
        if got == expected || *got == MirType::Void || *expected == MirType::Void {
            return;
        }
        // Tainted<T>가 sanitize 없이 비-Tainted T로 흘러가는 것 차단
        if got.is_tainted() && !expected.is_tainted() {
            self.errors.push(TypeError::new(
                "SN-TAINT-001",
                format!(
                    "{ctx}: 오염된 타입 '{}'을 sanitize 검증 없이 신뢰 타입 '{}'으로 전달할 수 없습니다.",
                    got.to_sig(),
                    expected.to_sig()
                ),
                span,
            ));
            return;
        }
        // Secret<T>가 일반 타입으로 언래핑되어 유출되는 것 차단
        if got.is_secret() && !expected.is_secret() {
            self.errors.push(TypeError::new(
                "SN-SECRET-001",
                format!(
                    "{ctx}: 비밀 타입 '{}'을 일반 타입 '{}'으로 노출할 수 없습니다.",
                    got.to_sig(),
                    expected.to_sig()
                ),
                span,
            ));
            return;
        }
        // Trusted<T> -> T 자동 승격 및 정수 간 호환(i32/i64/u64) 허용
        if let MirType::Trusted(inner) = got {
            if inner.as_ref() == expected {
                return;
            }
        }
        if got.is_int() && expected.is_int() {
            return;
        }
        if got.is_float() && expected.is_float() {
            return;
        }
        if let (MirType::Result(g_ok, g_err), MirType::Result(e_ok, e_err)) = (got, expected) {
            let ok_compat = g_ok == e_ok
                || **g_ok == MirType::Void
                || **e_ok == MirType::Void
                || (g_ok.is_int() && e_ok.is_int())
                || (g_ok.is_float() && e_ok.is_float());
            let err_compat = g_err == e_err
                || **g_err == MirType::Void
                || **e_err == MirType::Void
                || (g_err.is_int() && e_err.is_int());
            if !ok_compat || !err_compat {
                self.errors.push(TypeError::new(
                    "SN-TYPE-002",
                    format!(
                        "{ctx}: Result 타입 불일치 (기대: '{}', 실제: '{}').",
                        expected.to_sig(),
                        got.to_sig()
                    ),
                    span,
                ));
            }
            return;
        }
    }

    fn check_expr(&mut self, expr: &Expr, env: &HashMap<String, (MirType, bool)>) -> MirType {
        match expr {
            Expr::Int { .. } => MirType::I32,
            Expr::Float { .. } => MirType::F64,
            Expr::Bool { .. } => MirType::Bool,
            Expr::Str { .. } => MirType::Str,
            Expr::Ident { name, .. } => env.get(name).map(|x| x.0.clone()).unwrap_or(MirType::I32),
            Expr::Index { obj, index, .. } => {
                let obj_ty = self.check_expr(obj, env);
                self.check_expr(index, env);
                if obj_ty.is_secret() {
                    MirType::Secret(Box::new(MirType::I64))
                } else if obj_ty.is_tainted() {
                    MirType::Tainted(Box::new(MirType::I64))
                } else {
                    MirType::I64
                }
            }
            Expr::AddrOf { mutable, inner, .. } => {
                let it = self.check_expr(inner, env);
                MirType::Ref(Box::new(it), *mutable)
            }
            Expr::Deref { inner, .. } => {
                match self.check_expr(inner, env) {
                    MirType::Ref(t, _) => *t,
                    other => other,
                }
            }
            Expr::Field { obj, field, .. } => {
                let obj_ty = self.check_expr(obj, env);
                let field_ty = if let MirType::Struct(sname) = obj_ty.unwrap_security() {
                    self.struct_defs
                        .get(sname)
                        .and_then(|fields| fields.get(field))
                        .cloned()
                        .unwrap_or(MirType::I32)
                } else {
                    MirType::I32
                };
                // 상위 구조체의 Secret / Tainted 보안 래퍼를 필드 접근 결과에도 보존
                if obj_ty.is_secret() && !field_ty.is_secret() {
                    MirType::Secret(Box::new(field_ty))
                } else if obj_ty.is_tainted() && !field_ty.is_tainted() {
                    MirType::Tainted(Box::new(field_ty))
                } else {
                    field_ty
                }
            }
            Expr::Unary { op, operand, .. } => {
                let t = self.check_expr(operand, env);
                match op {
                    UnaryOp::Neg => t,
                    UnaryOp::Not => {
                        if t.is_secret() {
                            MirType::Secret(Box::new(MirType::Bool))
                        } else if t.is_tainted() {
                            MirType::Tainted(Box::new(MirType::Bool))
                        } else {
                            MirType::Bool
                        }
                    }
                }
            }
            Expr::Binary { op, left, right, .. } => {
                let lt = self.check_expr(left, env);
                let rt = self.check_expr(right, env);
                let base_ty = match op {
                    BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
                    | BinOp::And
                    | BinOp::Or => MirType::Bool,
                    _ => {
                        if *lt.unwrap_security() == MirType::F64 || *rt.unwrap_security() == MirType::F64 {
                            MirType::F64
                        } else if *lt.unwrap_security() == MirType::F32 || *rt.unwrap_security() == MirType::F32 {
                            MirType::F32
                        } else if *lt.unwrap_security() == MirType::I64 || *rt.unwrap_security() == MirType::I64 {
                            MirType::I64
                        } else {
                            MirType::I32
                        }
                    }
                };
                // Secret(최우선) 및 Tainted 래퍼를 산술·비교·논리 연산 결과 전체에 전파
                if lt.is_secret() || rt.is_secret() {
                    MirType::Secret(Box::new(base_ty))
                } else if lt.is_tainted() || rt.is_tainted() {
                    MirType::Tainted(Box::new(base_ty))
                } else {
                    base_ty
                }
            }
            Expr::Call { callee, args, span } => {
                let arg_types: Vec<MirType> = args.iter().map(|a| self.check_expr(a, env)).collect();

                // 1) Secret<T> 출력 싱크 노출 차단
                if SECRET_OUTPUT_SINKS.iter().any(|s| callee == s || callee.starts_with(&format!("{s}_"))) {
                    for at in &arg_types {
                        if at.is_secret() {
                            self.errors.push(TypeError::new(
                                "SN-SECRET-001",
                                format!("비밀값({})을 출력 함수 '{callee}'에 직접 전달할 수 없습니다.", at.to_sig()),
                                *span,
                            ));
                        }
                    }
                }

                // 2) Tainted<T> 민감 싱크 직결 차단
                let is_sensitive_sink = TAINTED_SENSITIVE_SINKS
                    .iter()
                    .any(|s| callee == s || callee.starts_with(&format!("{s}_")));
                if is_sensitive_sink {
                    for at in &arg_types {
                        if at.is_tainted() {
                            self.errors.push(TypeError::new(
                                "SN-TAINT-001",
                                format!(
                                    "오염 입력({})이 sanitize 없이 민감 싱크 '{callee}'로 전달되었습니다.",
                                    at.to_sig()
                                ),
                                *span,
                            ));
                        }
                    }
                }

                // 3) Capability Effect 위반 검사 (pure 함수가 부수효과 함수 호출 시 차단)
                let caller_is_pure = self.fn_effects.len() == 1 && self.fn_effects.contains(&EffectKind::Pure);
                if let Some(sig) = self.fn_sigs.get(callee) {
                    if args.len() != sig.params.len() {
                        self.errors.push(TypeError::new(
                            "SN-ARITY-001",
                            format!(
                                "함수 '{callee}'는 인자 {}개가 필요하지만 {}개가 전달되었습니다.",
                                sig.params.len(),
                                args.len()
                            ),
                            *span,
                        ));
                    }
                    let callee_has_effect = sig.effects.iter().any(|e| *e != EffectKind::Pure);
                    if callee_has_effect {
                        for eff in &sig.effects {
                            if *eff != EffectKind::Pure && (caller_is_pure || !self.fn_effects.contains(eff)) {
                                self.errors.push(TypeError::new(
                                    "SN-EFF-001",
                                    format!(
                                        "함수 '{}'는 '{}' 효과를 허용하지 않아 '{callee}'를 호출할 수 없습니다.",
                                        self.fn_name,
                                        eff.as_str()
                                    ),
                                    *span,
                                ));
                            }
                        }
                    }
                    // 매개변수 Taint/Secret 호환성 엄격 검사 (이름 접두사 기반 우회 금지;
                    // sanitize_i32 등은 시그니처 자체가 Tainted<i32>를 선언하므로 자연 통과)
                    for (at, pt) in arg_types.iter().zip(sig.params.iter()) {
                        self.check_assignable(at, pt, *span, &format!("'{callee}' 호출 인자"));
                    }
                    sig.ret_type.clone()
                } else {
                    // 미등록 민감 싱크 호출도 pure 함수에서 차단
                    if is_sensitive_sink && caller_is_pure {
                        self.errors.push(TypeError::new(
                            "SN-EFF-001",
                            format!(
                                "pure 함수 '{}' 내부에서 부수효과 싱크 '{callee}'를 호출할 수 없습니다.",
                                self.fn_name
                            ),
                            *span,
                        ));
                    }
                    MirType::I32
                }
            }
            Expr::StructInit { name, fields, span } => {
                for (fname, fexpr) in fields {
                    let fty = self.check_expr(fexpr, env);
                    if let Some(sfields) = self.struct_defs.get(name) {
                        if let Some(expected) = sfields.get(fname) {
                            self.check_assignable(&fty, expected, *span, &format!("구조체 '{name}.{fname}'"));
                        }
                    }
                }
                MirType::Struct(name.clone())
            }
            Expr::OkVal { inner, .. } => {
                let it = self.check_expr(inner, env);
                MirType::Result(Box::new(it), Box::new(MirType::Str))
            }
            Expr::ErrVal { inner, .. } => {
                self.check_expr(inner, env);
                MirType::Result(Box::new(MirType::Void), Box::new(MirType::Str))
            }
            Expr::Try { inner, .. } => {
                let it = self.check_expr(inner, env);
                match it {
                    MirType::Result(ok, _) => *ok,
                    other => other,
                }
            }
        }
    }
}

fn expr_is_float(
    e: &Expr,
    env: &HashMap<String, (MirType, bool)>,
    fn_sigs: &HashMap<String, FnSigInfo>,
    struct_defs: &HashMap<String, HashMap<String, MirType>>,
) -> bool {
    match e {
        Expr::Float { .. } => true,
        Expr::Ident { name, .. } => env.get(name).is_some_and(|(t, _)| t.is_float()),
        Expr::Unary { op: UnaryOp::Neg, operand, .. } => {
            expr_is_float(operand, env, fn_sigs, struct_defs)
        }
        Expr::Binary { op, left, right, .. } => {
            matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div)
                && (expr_is_float(left, env, fn_sigs, struct_defs)
                    || expr_is_float(right, env, fn_sigs, struct_defs))
        }
        Expr::Call { callee, .. } => {
            fn_sigs.get(callee).is_some_and(|s| s.ret_type.is_float())
                || (callee.starts_with("f64_")
                    && !matches!(callee.as_str(), "f64_to_i64" | "f64_lt" | "f64_eq"))
        }
        Expr::Field { obj, field, .. } => {
            if let Expr::Ident { name, .. } = obj.as_ref() {
                if let Some((MirType::Struct(sn), _)) = env.get(name).map(|(t, m)| (t.unwrap_security(), *m)) {
                    return struct_defs
                        .get(sn)
                        .and_then(|fs| fs.get(field))
                        .is_some_and(MirType::is_float);
                }
            }
            false
        }
        Expr::OkVal { inner, .. } | Expr::Try { inner, .. } => {
            expr_is_float(inner, env, fn_sigs, struct_defs)
        }
        _ => false,
    }
}

fn lower_stmt_typed(
    st: &Stmt,
    env: &HashMap<String, (MirType, bool)>,
    fn_sigs: &HashMap<String, FnSigInfo>,
    struct_defs: &HashMap<String, HashMap<String, MirType>>,
) -> MirStmt {
    match st {
        Stmt::Let { name, mutable, ty, value, .. } => MirStmt::Let {
            name: name.clone(),
            mutable: *mutable,
            ty: ty.as_ref().and_then(|t| MirType::parse_sig(&t.to_sig()).ok()),
            value: lower_expr_typed(value, env, fn_sigs, struct_defs),
        },
        Stmt::Assign { name, value, .. } => MirStmt::Assign {
            name: name.clone(),
            value: lower_expr_typed(value, env, fn_sigs, struct_defs),
        },
        Stmt::If { cond, then_body, else_body, .. } => MirStmt::If {
            cond: lower_expr_typed(cond, env, fn_sigs, struct_defs),
            then_body: then_body.iter().map(|s| lower_stmt_typed(s, env, fn_sigs, struct_defs)).collect(),
            else_body: else_body.iter().map(|s| lower_stmt_typed(s, env, fn_sigs, struct_defs)).collect(),
        },
        Stmt::While { cond, invariant, body, .. } => MirStmt::While {
            cond: lower_expr_typed(cond, env, fn_sigs, struct_defs),
            invariant: invariant.as_ref().map(|e| lower_expr_typed(e, env, fn_sigs, struct_defs)),
            body: body.iter().map(|s| lower_stmt_typed(s, env, fn_sigs, struct_defs)).collect(),
        },
        Stmt::Prove { expr, .. } => MirStmt::Prove(lower_expr_typed(expr, env, fn_sigs, struct_defs)),
        Stmt::Decreases { expr, .. } => MirStmt::Decreases(lower_expr_typed(expr, env, fn_sigs, struct_defs)),
        Stmt::UnsafeBlock { body, .. } => {
            MirStmt::UnsafeBlock(body.iter().map(|s| lower_stmt_typed(s, env, fn_sigs, struct_defs)).collect())
        }
        Stmt::Break { .. } => MirStmt::Break,
        Stmt::Continue { .. } => MirStmt::Continue,
        Stmt::Return { value, .. } => {
            MirStmt::Return(value.as_ref().map(|e| lower_expr_typed(e, env, fn_sigs, struct_defs)))
        }
        Stmt::ExprStmt { expr, .. } => MirStmt::ExprStmt(lower_expr_typed(expr, env, fn_sigs, struct_defs)),
    }
}

fn lower_expr_typed(
    e: &Expr,
    env: &HashMap<String, (MirType, bool)>,
    fn_sigs: &HashMap<String, FnSigInfo>,
    struct_defs: &HashMap<String, HashMap<String, MirType>>,
) -> MirExpr {
    match e {
        Expr::Int { value, .. } => MirExpr::Int(*value),
        Expr::Float { value, .. } => {
            let bits = value.parse::<f64>().unwrap_or(0.0).to_bits();
            MirExpr::Float(bits)
        }
        Expr::Bool { value, .. } => MirExpr::Bool(*value),
        Expr::Str { value, .. } => MirExpr::Str(value.clone()),
        Expr::Ident { name, .. } => MirExpr::Var(name.clone()),
        Expr::Field { obj, field, .. } => {
            MirExpr::Field(Box::new(lower_expr_typed(obj, env, fn_sigs, struct_defs)), field.clone())
        }
        Expr::Index { obj, index, .. } => MirExpr::Call(
            "mem_get_i64".to_string(),
            vec![
                lower_expr_typed(obj, env, fn_sigs, struct_defs),
                lower_expr_typed(index, env, fn_sigs, struct_defs),
            ],
        ),
        Expr::AddrOf { inner, .. } | Expr::Deref { inner, .. } => {
            lower_expr_typed(inner, env, fn_sigs, struct_defs)
        }
        Expr::Unary { op, operand, .. } => MirExpr::Unary(
            match op {
                UnaryOp::Neg => MirUnaryOp::Neg,
                UnaryOp::Not => MirUnaryOp::Not,
            },
            Box::new(lower_expr_typed(operand, env, fn_sigs, struct_defs)),
        ),
        Expr::Binary { op, left, right, .. } => {
            let is_flt = expr_is_float(left, env, fn_sigs, struct_defs)
                || expr_is_float(right, env, fn_sigs, struct_defs);
            let mop = match op {
                BinOp::Add => if is_flt { MirBinOp::FAdd } else { MirBinOp::Add },
                BinOp::Sub => if is_flt { MirBinOp::FSub } else { MirBinOp::Sub },
                BinOp::Mul => if is_flt { MirBinOp::FMul } else { MirBinOp::Mul },
                BinOp::Div => if is_flt { MirBinOp::FDiv } else { MirBinOp::Div },
                BinOp::Rem => MirBinOp::Rem,
                BinOp::Eq => MirBinOp::Eq,
                BinOp::Ne => MirBinOp::Ne,
                BinOp::Lt => MirBinOp::Lt,
                BinOp::Le => MirBinOp::Le,
                BinOp::Gt => MirBinOp::Gt,
                BinOp::Ge => MirBinOp::Ge,
                BinOp::And => MirBinOp::And,
                BinOp::Or => MirBinOp::Or,
            };
            MirExpr::Binary(
                mop,
                Box::new(lower_expr_typed(left, env, fn_sigs, struct_defs)),
                Box::new(lower_expr_typed(right, env, fn_sigs, struct_defs)),
            )
        }
        Expr::Call { callee, args, .. } => MirExpr::Call(
            callee.clone(),
            args.iter().map(|a| lower_expr_typed(a, env, fn_sigs, struct_defs)).collect(),
        ),
        Expr::StructInit { name, fields, .. } => MirExpr::StructInit(
            name.clone(),
            fields
                .iter()
                .map(|(k, v)| (k.clone(), lower_expr_typed(v, env, fn_sigs, struct_defs)))
                .collect(),
        ),
        Expr::OkVal { inner, .. } => {
            MirExpr::OkVal(Box::new(lower_expr_typed(inner, env, fn_sigs, struct_defs)))
        }
        Expr::ErrVal { inner, .. } => {
            MirExpr::ErrVal(Box::new(lower_expr_typed(inner, env, fn_sigs, struct_defs)))
        }
        Expr::Try { inner, .. } => {
            MirExpr::Try(Box::new(lower_expr_typed(inner, env, fn_sigs, struct_defs)))
        }
    }
}

fn lower_expr(e: &Expr) -> MirExpr {
    let empty_env = HashMap::new();
    let empty_sigs = HashMap::new();
    let empty_structs = HashMap::new();
    lower_expr_typed(e, &empty_env, &empty_sigs, &empty_structs)
}
