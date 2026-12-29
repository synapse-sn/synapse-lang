//! Micro-TCB 정적 검증기 (`E45`, `E47`, `E72`, `E81`, `E82`, `E83`, `E86`, `E91`, `E92`)

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::config::*;

#[derive(Debug, Clone)]
struct ClosureSig {
    params: Vec<String>,
    param_types: Vec<Option<TypeRef>>,
    body: Vec<Stmt>,
    captured_vars: HashMap<String, (bool, SecurityTag)>,
    return_sec: SecurityTag,
}

#[derive(Debug, Clone)]
struct VarInfo {
    mutable: bool,
    security: SecurityTag,
    closure: Option<Box<ClosureSig>>,
}

#[derive(Debug, Clone)]
struct ExprInfo {
    security: SecurityTag,
    closure: Option<Box<ClosureSig>>,
}

impl ExprInfo {
    fn plain() -> Self {
        Self {
            security: SecurityTag::Plain,
            closure: None,
        }
    }

    fn with_sec(security: SecurityTag) -> Self {
        Self {
            security,
            closure: None,
        }
    }
}

#[derive(Clone, Copy)]
struct VerifyCtx<'a> {
    func: &'a FnDecl,
    forbid_unsafe: bool,
    fn_effects: &'a HashMap<String, u32>,
    fn_never_panics: &'a HashSet<&'a str>,
    fn_total: &'a HashSet<&'a str>,
    extern_set: &'a HashSet<&'a str>,
    enum_map: &'a HashMap<&'a str, Vec<&'a str>>,
    recheck_depth: usize,
}

fn merge_security(a: SecurityTag, b: SecurityTag) -> SecurityTag {
    if a == SecurityTag::Secret || b == SecurityTag::Secret {
        SecurityTag::Secret
    } else if a == SecurityTag::Tainted || b == SecurityTag::Tainted {
        SecurityTag::Tainted
    } else if a == SecurityTag::Trusted && b == SecurityTag::Trusted {
        SecurityTag::Trusted
    } else {
        SecurityTag::Plain
    }
}

fn combine_ret_sec(acc: &mut Option<SecurityTag>, next: SecurityTag) {
    *acc = Some(match acc.take() {
        None => next,
        Some(prev) => merge_security(prev, next),
    });
}

pub fn verify_program(prog: &Program, forbid_unsafe: bool) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut fn_effects: HashMap<String, u32> = HashMap::new();
    let mut fn_never_panics: HashSet<&str> = HashSet::new();
    let mut fn_total: HashSet<&str> = HashSet::new();
    for f in &prog.functions {
        fn_effects.insert(f.name.clone(), f.effects_mask);
        if f.is_never_panics || f.is_total {
            fn_never_panics.insert(f.name.as_str());
        }
        if f.is_total {
            fn_total.insert(f.name.as_str());
        }
    }
    let extern_set: HashSet<&str> = prog.extern_fns.iter().map(String::as_str).collect();
    let mut enum_map: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in &prog.enums {
        enum_map.insert(
            e.name.as_str(),
            e.variants.iter().map(|(v, _)| v.as_str()).collect(),
        );
    }

    // 최상위 `const` 초기식도 순수 컨텍스트로 정적 검사하여 `IfExpr`/`Closure` 우회를 차단한다.
    if !prog.consts.is_empty() {
        let const_fn = FnDecl {
            name: "<const>".to_string(),
            is_pub: false,
            is_never_panics: false,
            is_total: false,
            params: Vec::new(),
            ret_ty: None,
            requires: Vec::new(),
            ensures: Vec::new(),
            effects_mask: EFF_PURE,
            has_effects_clause: true,
            body: Vec::new(),
            span: Span { line: 1, col: 1 },
        };
        let const_ctx = VerifyCtx {
            func: &const_fn,
            forbid_unsafe,
            fn_effects: &fn_effects,
            fn_never_panics: &fn_never_panics,
            fn_total: &fn_total,
            extern_set: &extern_set,
            enum_map: &enum_map,
            recheck_depth: 0,
        };
        let mut const_vars: HashMap<String, VarInfo> = HashMap::new();
        let mut const_frozen: HashSet<String> = HashSet::new();
        for c in &prog.consts {
            let info = check_expr(&c.value, &const_ctx, &const_vars, &mut const_frozen, &mut diags);
            const_vars.insert(
                c.name.clone(),
                VarInfo {
                    mutable: false,
                    security: info.security,
                    closure: info.closure,
                },
            );
        }
    }

    for f in &prog.functions {
        if f.is_total && (f.effects_mask & (EFF_IO | EFF_FS | EFF_NET | EFF_SHELL | EFF_FFI)) != 0 {
            diags.push(Diagnostic {
                code: ERR_TOTAL.to_string(),
                id: "SN-TOTAL-002".to_string(),
                line: f.span.line,
                col: f.span.col,
                message: format!(
                    "`#[total]` 함수 `{}`는 외부 부수효과(IO/FS/Net/Shell/FFI)를 가질 수 없습니다.",
                    f.name
                ),
                fix: "`effects { pure }` 또는 `effects { mem }`만 허용되도록 부수효과를 제거하세요.".to_string(),
            });
        }
        let mut vars: HashMap<String, VarInfo> = HashMap::new();
        for p in &f.params {
            vars.insert(
                p.name.clone(),
                VarInfo {
                    mutable: false,
                    security: p.ty.security.clone(),
                    closure: None,
                },
            );
        }
        let mut frozen_islands: HashSet<String> = HashSet::new();
        let mut held_locks: Vec<i64> = Vec::new();
        let ctx = VerifyCtx {
            func: f,
            forbid_unsafe,
            fn_effects: &fn_effects,
            fn_never_panics: &fn_never_panics,
            fn_total: &fn_total,
            extern_set: &extern_set,
            enum_map: &enum_map,
            recheck_depth: 0,
        };

        let _ = check_stmts(
            &f.body,
            &ctx,
            &mut vars,
            &mut frozen_islands,
            &mut held_locks,
            &mut diags,
            false,
        );
    }

    diags
}

fn check_leveled_lock_call(
    expr: &Expr,
    held_locks: &mut Vec<i64>,
    diags: &mut Vec<Diagnostic>,
) {
    if let Expr::Call { callee, args, span } = expr {
        if callee == "lock_acquire_level" {
            match args.get(1) {
                Some(Expr::Int { value: lvl, .. }) => {
                    if let Some(&top) = held_locks.last() {
                        if *lvl >= top {
                            diags.push(Diagnostic {
                                code: ERR_DEADLOCK.to_string(),
                                id: "SN-DEADLOCK-001".to_string(),
                                line: span.line,
                                col: span.col,
                                message: format!(
                                    "계층 락 순서 위반: 보유 최상위 레벨 {} 이상인 레벨 {}을(를) 획득할 수 없습니다.",
                                    top, lvl
                                ),
                                fix: "락은 반드시 엄격 감소 레벨 순서(new_level < held_top_level)로 획득하세요.".to_string(),
                            });
                            return;
                        }
                    }
                    held_locks.push(*lvl);
                }
                _ => {
                    diags.push(Diagnostic {
                        code: ERR_DEADLOCK.to_string(),
                        id: "SN-DEADLOCK-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`lock_acquire_level`의 2번째 인자(레벨)는 컴파일 타임 정수 상수여야 합니다.".to_string(),
                        fix: "고정 정수 레벨(예: `lock_acquire_level(lk, 10)`)을 지정하세요.".to_string(),
                    });
                }
            }
        } else if callee == "lock_release_level" {
            if let Some(Expr::Int { value: lvl, .. }) = args.get(1) {
                if let Some(pos) = held_locks.iter().rposition(|&x| x == *lvl) {
                    held_locks.remove(pos);
                } else {
                    diags.push(Diagnostic {
                        code: ERR_DEADLOCK.to_string(),
                        id: "SN-DEADLOCK-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!("보유 중이지 않은 계층 락 레벨 {}을(를) 해제하려 했습니다.", lvl),
                        fix: "획득한 레벨과 동일한 레벨로 `lock_release_level`을 호출하세요.".to_string(),
                    });
                }
            }
        }
    }
}

fn check_stmts(
    stmts: &[Stmt],
    ctx: &VerifyCtx<'_>,
    vars: &mut HashMap<String, VarInfo>,
    frozen_islands: &mut HashSet<String>,
    held_locks: &mut Vec<i64>,
    diags: &mut Vec<Diagnostic>,
    is_value_block: bool,
) -> Option<SecurityTag> {
    let mut ret_sec: Option<SecurityTag> = None;

    for (idx, stmt) in stmts.iter().enumerate() {
        let is_last = idx + 1 == stmts.len();
        match stmt {
            Stmt::Let { name, mutable, ty, value, .. } => {
                check_leveled_lock_call(value, held_locks, diags);
                let val_info = check_expr(value, ctx, vars, frozen_islands, diags);
                let declared_sec = ty
                    .as_ref()
                    .map(|t| t.security.clone())
                    .unwrap_or(SecurityTag::Plain);
                let final_sec = match (&declared_sec, &val_info.security) {
                    (SecurityTag::Trusted, SecurityTag::Tainted) => {
                        diags.push(Diagnostic {
                            code: ERR_TAINT.to_string(),
                            id: "SN-SEC-001".to_string(),
                            line: value.span().line,
                            col: value.span().col,
                            message: format!(
                                "오염된(Tainted) 값을 검증 없이 Trusted 바인딩 '{}'에 대입할 수 없습니다.",
                                name
                            ),
                            fix: "`sanitize_i32(val, min, max)` 같은 살균 함수를 거쳐 Trusted<T>로 승격하세요.".to_string(),
                        });
                        SecurityTag::Trusted
                    }
                    (SecurityTag::Plain, sec) if *sec != SecurityTag::Plain => sec.clone(),
                    _ => declared_sec,
                };
                vars.insert(
                    name.clone(),
                    VarInfo {
                        mutable: *mutable,
                        security: final_sec,
                        closure: val_info.closure,
                    },
                );
            }
            Stmt::Assign { name, value, span } => {
                let val_info = check_expr(value, ctx, vars, frozen_islands, diags);
                if let Some(info) = vars.get_mut(name) {
                    if !info.mutable {
                        diags.push(Diagnostic {
                            code: ERR_MUT.to_string(),
                            id: "SN-MUT-001".to_string(),
                            line: span.line,
                            col: span.col,
                            message: format!("불변 변수 '{}'에 재대입할 수 없습니다.", name),
                            fix: format!("선언부를 `let mut {} = ...;`로 변경하세요.", name),
                        });
                    }
                    if info.security == SecurityTag::Trusted && val_info.security == SecurityTag::Tainted {
                        diags.push(Diagnostic {
                            code: ERR_TAINT.to_string(),
                            id: "SN-SEC-001".to_string(),
                            line: value.span().line,
                            col: value.span().col,
                            message: format!(
                                "오염된(Tainted) 값을 검증 없이 Trusted 변수 '{}'에 재대입할 수 없습니다.",
                                name
                            ),
                            fix: "`sanitize_i32(val, min, max)` 같은 살균 함수를 거쳐 Trusted<T>로 승격하세요.".to_string(),
                        });
                    } else if val_info.security != SecurityTag::Plain {
                        info.security = val_info.security;
                    }
                    info.closure = val_info.closure;
                }
            }
            Stmt::FieldAssign { obj, value, span, .. } => {
                let _ = check_expr(value, ctx, vars, frozen_islands, diags);
                if let Some(info) = vars.get(obj) {
                    if !info.mutable {
                        diags.push(Diagnostic {
                            code: ERR_MUT.to_string(),
                            id: "SN-MUT-001".to_string(),
                            line: span.line,
                            col: span.col,
                            message: format!("불변 구조체 '{}'의 필드를 수정할 수 없습니다.", obj),
                            fix: format!("`let mut {} = ...;`로 가변 선언하세요.", obj),
                        });
                    }
                }
            }
            Stmt::IndexAssign { obj, index, value, span } => {
                let idx_info = check_expr(index, ctx, vars, frozen_islands, diags);
                if idx_info.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값을 배열 인덱스로 사용하면 캐시 타이밍 부채널이 노출됩니다.".to_string(),
                        fix: "비밀값 인덱싱 대신 상수-시간 비트 마스크 선택을 사용하세요.".to_string(),
                    });
                }
                let _ = check_expr(value, ctx, vars, frozen_islands, diags);
                let _ = obj;
            }
            Stmt::If { cond, then_body, else_body, span } => {
                let cinfo = check_expr(cond, ctx, vars, frozen_islands, diags);
                if cinfo.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값이 `if` 분기 조건에 유입되어 타이밍 누설 위험이 있습니다.".to_string(),
                        fix: "비밀값 분기 대신 비트마스크 기반 상수-시간 선택(`ct_select`)을 사용하세요.".to_string(),
                    });
                }
                let mut then_vars = vars.clone();
                let mut then_frozen = frozen_islands.clone();
                let mut then_locks = held_locks.clone();
                if let Some(s) = check_stmts(then_body, ctx, &mut then_vars, &mut then_frozen, &mut then_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                let mut else_vars = vars.clone();
                let mut else_frozen = frozen_islands.clone();
                let mut else_locks = held_locks.clone();
                if let Some(s) = check_stmts(else_body, ctx, &mut else_vars, &mut else_frozen, &mut else_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
            }
            Stmt::While { cond, invariant, decreases, body, span } => {
                let cinfo = check_expr(cond, ctx, vars, frozen_islands, diags);
                if cinfo.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값이 `while` 반복 조건에 유입되어 타이밍 누설 위험이 있습니다.".to_string(),
                        fix: "고정 반복 횟수 루프와 비트마스크 조건부 갱신을 사용하세요.".to_string(),
                    });
                }
                if let Some(inv) = invariant {
                    let _ = check_expr(inv, ctx, vars, frozen_islands, diags);
                }
                if let Some(dec) = decreases {
                    let _ = check_expr(dec, ctx, vars, frozen_islands, diags);
                } else if ctx.func.is_total {
                    diags.push(Diagnostic {
                        code: ERR_TOTAL.to_string(),
                        id: "SN-TOTAL-002".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`#[total]` 함수의 `while` 루프에는 종료 척도 `decreases { ... }`가 필요합니다.".to_string(),
                        fix: "`while i > 0 decreases { i } { ... }` 형태로 단조 감소 척도를 명시하세요.".to_string(),
                    });
                }
                let mut loop_vars = vars.clone();
                let mut loop_frozen = frozen_islands.clone();
                let mut loop_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut loop_vars, &mut loop_frozen, &mut loop_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
            }
            Stmt::Prove { expr, span } => {
                let _ = check_expr(expr, ctx, vars, frozen_islands, diags);
                if matches!(expr, Expr::Bool { value: false, .. } | Expr::Int { value: 0, .. }) {
                    diags.push(Diagnostic {
                        code: ERR_PROVE.to_string(),
                        id: "SN-PROVE-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`prove { ... }` 보조정리가 정적으로 거짓으로 판정되었습니다.".to_string(),
                        fix: "사전조건(`requires { ... }`)이나 분기 가드를 보강해 보조정리가 항상 성립하게 만드세요.".to_string(),
                    });
                }
            }
            Stmt::Loop { body, span } => {
                if ctx.func.is_total {
                    diags.push(Diagnostic {
                        code: ERR_TOTAL.to_string(),
                        id: "SN-TOTAL-002".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`#[total]` 함수는 무한 가능한 `loop { ... }`를 사용할 수 없습니다.".to_string(),
                        fix: "유계 `while ... decreases { ... }` 루프로 교체하세요.".to_string(),
                    });
                }
                let mut inner_vars = vars.clone();
                let mut inner_frozen = frozen_islands.clone();
                let mut inner_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut inner_vars, &mut inner_frozen, &mut inner_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
            }
            Stmt::Region { body, .. } => {
                let mut inner_vars = vars.clone();
                let mut inner_frozen = frozen_islands.clone();
                let mut inner_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut inner_vars, &mut inner_frozen, &mut inner_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
            }
            Stmt::Defer { body, .. } => {
                let mut inner_vars = vars.clone();
                let mut inner_frozen = frozen_islands.clone();
                let mut inner_locks = held_locks.clone();
                let _ = check_stmts(body, ctx, &mut inner_vars, &mut inner_frozen, &mut inner_locks, diags, false);
            }
            Stmt::Unsafe { body, span } => {
                if ctx.forbid_unsafe {
                    diags.push(Diagnostic {
                        code: ERR_UNSAFE_FORBIDDEN.to_string(),
                        id: "SN-UNSAFE-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`--forbid-unsafe` 정책에서 `unsafe` 블록은 허용되지 않습니다.".to_string(),
                        fix: "`unsafe` 블록을 제거하거나 안전한 `OWN-ISLAND` / 표준 API를 사용하세요.".to_string(),
                    });
                }
                let mut inner_vars = vars.clone();
                let mut inner_frozen = frozen_islands.clone();
                let mut inner_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut inner_vars, &mut inner_frozen, &mut inner_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
            }
            Stmt::Match { subject, arms, span } => {
                let sinfo = check_expr(subject, ctx, vars, frozen_islands, diags);
                if sinfo.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값에 대한 `match` 분기는 타이밍 누설 위험이 있습니다.".to_string(),
                        fix: "비밀값 분기 대신 비트마스크 기반 상수-시간 연산을 사용하세요.".to_string(),
                    });
                }
                let mut has_wildcard = false;
                let mut matched_enum: Option<&str> = None;
                let mut covered: HashSet<&str> = HashSet::new();

                for arm in arms {
                    let mut arm_vars = vars.clone();
                    match &arm.pattern {
                        MatchPattern::Wildcard => has_wildcard = true,
                        MatchPattern::Int(_) => {}
                        MatchPattern::EnumVariant { enum_name, variant, bindings } => {
                            if let Some(en) = enum_name {
                                matched_enum = Some(en.as_str());
                            }
                            covered.insert(variant.as_str());
                            for b in bindings {
                                arm_vars.insert(
                                    b.clone(),
                                    VarInfo {
                                        mutable: false,
                                        security: SecurityTag::Plain,
                                        closure: None,
                                    },
                                );
                            }
                        }
                    }
                    let mut arm_frozen = frozen_islands.clone();
                    let mut arm_locks = held_locks.clone();
                    if let Some(s) = check_stmts(&arm.body, ctx, &mut arm_vars, &mut arm_frozen, &mut arm_locks, diags, false) {
                        combine_ret_sec(&mut ret_sec, s);
                    }
                }

                if !has_wildcard {
                    if let Some(ename) = matched_enum {
                        if let Some(all_vars) = ctx.enum_map.get(ename) {
                            let missing: Vec<&str> = all_vars
                                .iter()
                                .copied()
                                .filter(|v| !covered.contains(v))
                                .collect();
                            if !missing.is_empty() {
                                diags.push(Diagnostic {
                                    code: ERR_MATCH_EXHAUSTIVE.to_string(),
                                    id: "SN-MATCH-001".to_string(),
                                    line: span.line,
                                    col: span.col,
                                    message: format!(
                                        "`match` 문이 열거형 `{}`의 변형({})을 누락했습니다.",
                                        ename,
                                        missing.join(", ")
                                    ),
                                    fix: format!(
                                        "누락된 `{}::{}` 분기 또는 `_ => {{ ... }}` 기본 분기를 추가하세요.",
                                        ename, missing[0]
                                    ),
                                });
                            }
                        }
                    }
                }
            }
            Stmt::Return { value: Some(v), .. } => {
                let info = check_expr(v, ctx, vars, frozen_islands, diags);
                combine_ret_sec(&mut ret_sec, info.security);
            }
            Stmt::Return { value: None, .. } => {
                combine_ret_sec(&mut ret_sec, SecurityTag::Plain);
            }
            Stmt::ExprStmt { expr: v, .. } => {
                check_leveled_lock_call(v, held_locks, diags);
                let info = check_expr(v, ctx, vars, frozen_islands, diags);
                if is_value_block && is_last {
                    combine_ret_sec(&mut ret_sec, info.security);
                }
            }
            Stmt::Break { .. } | Stmt::Continue { .. } => {}
        }
    }

    ret_sec
}

fn required_effect_for_builtin(name: &str) -> u32 {
    match name {
        "print_i64" | "print_i32" | "print_f64" | "print_str" | "println" | "sys_write_buf" => {
            EFF_IO
        }
        "mem_alloc" | "mem_free" | "mem_get_i64" | "mem_set_i64" | "mem_get_u8"
        | "mem_set_u8" | "mem_get_f64" | "mem_set_f64" | "island_new" | "island_alloc"
        | "island_freeze" | "freeze" | "island_drop" | "island_reset"
        | "island_share_clone" | "island_share_release" | "island_stats_bytes"
        | "memfs_new" | "memfs_put" | "memfs_exists" | "memfs_get" | "memfs_free"
        | "prov_new" | "prov_derive" | "prov_set_fs" | "prov_set_clock_at"
        | "mock_clock_advance" | "prov_free" | "svc_time_ms" | "svc_fs_exists"
        | "svc_fs_read" | "prop_tape_new" | "prop_tape_free" | "prop_i64"
        | "fut_scope_new" | "fut_scope_free" | "rt_tick"
        | "lock_new" | "lock_free" | "lock_acquire_level" | "lock_release_level" => EFF_MEM,
        "cslab_new" | "cslab_alloc" | "cslab_pin" | "cslab_unpin" | "cslab_collect_full"
        | "cslab_live_count" | "cslab_get_ptr" | "cslab_free" | "gcdom_new" => EFF_GC,
        "dll_open" | "dll_sym" | "dll_call0" | "dll_call1" | "dll_call2" | "dll_call3"
        | "dll_call4" | "dll_call5" | "dll_call6" => EFF_FFI,
        _ => EFF_PURE,
    }
}

fn effect_label(bit: u32) -> &'static str {
    match bit {
        EFF_IO => "io",
        EFF_MEM => "mem",
        EFF_GC => "gc",
        EFF_FFI => "ffi",
        EFF_FS => "fs",
        EFF_NET => "net",
        EFF_SHELL => "shell",
        _ => "pure",
    }
}

/// 호출 지점의 실제 인자 보안 태그와 현재 동결 아일랜드 집합을 반영해 클로저 본문을 재검증한다.
fn recheck_closure_call(
    sig: &ClosureSig,
    arg_secs: &[SecurityTag],
    call_span: Span,
    ctx: &VerifyCtx<'_>,
    frozen_islands: &HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) -> SecurityTag {
    let mut call_vars: HashMap<String, VarInfo> = sig
        .captured_vars
        .iter()
        .map(|(k, (mutable, sec))| {
            (
                k.clone(),
                VarInfo {
                    mutable: *mutable,
                    security: sec.clone(),
                    closure: None,
                },
            )
        })
        .collect();

    for (idx, pname) in sig.params.iter().enumerate() {
        let decl_sec = sig
            .param_types
            .get(idx)
            .and_then(|t| t.as_ref())
            .map(|t| t.security.clone())
            .unwrap_or(SecurityTag::Plain);
        let arg_sec = arg_secs.get(idx).cloned().unwrap_or(SecurityTag::Plain);
        let psec = match (&decl_sec, &arg_sec) {
            (SecurityTag::Trusted, SecurityTag::Tainted) => {
                diags.push(Diagnostic {
                    code: ERR_TAINT.to_string(),
                    id: "SN-SEC-001".to_string(),
                    line: call_span.line,
                    col: call_span.col,
                    message: format!(
                        "오염된(Tainted) 인자를 클로저의 Trusted 파라미터 '{}'에 전달할 수 없습니다.",
                        pname
                    ),
                    fix: "`sanitize_i32(...)`로 살균된 Trusted<T> 값을 전달하세요.".to_string(),
                });
                SecurityTag::Trusted
            }
            (SecurityTag::Plain, sec) => sec.clone(),
            (sec, SecurityTag::Plain) => sec.clone(),
            _ => merge_security(decl_sec, arg_sec),
        };
        call_vars.insert(
            pname.clone(),
            VarInfo {
                mutable: false,
                security: psec,
                closure: None,
            },
        );
    }

    let mut call_frozen = frozen_islands.clone();
    let mut call_locks: Vec<i64> = Vec::new();
    let mut tmp_diags = Vec::new();
    let next_ctx = VerifyCtx {
        recheck_depth: ctx.recheck_depth + 1,
        ..*ctx
    };
    let ret_sec = check_stmts(
        &sig.body,
        &next_ctx,
        &mut call_vars,
        &mut call_frozen,
        &mut call_locks,
        &mut tmp_diags,
        true,
    )
    .unwrap_or(SecurityTag::Plain);

    for d in tmp_diags {
        let dup = diags
            .iter()
            .any(|e| e.code == d.code && e.line == d.line && e.col == d.col);
        if !dup {
            diags.push(d);
        }
    }
    ret_sec
}

fn check_expr(
    expr: &Expr,
    ctx: &VerifyCtx<'_>,
    vars: &HashMap<String, VarInfo>,
    frozen_islands: &mut HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) -> ExprInfo {
    match expr {
        Expr::Int { .. } | Expr::Float { .. } | Expr::Bool { .. } | Expr::Str { .. } => {
            ExprInfo::plain()
        }
        Expr::Ident { name, .. } => vars
            .get(name)
            .map(|v| ExprInfo {
                security: v.security.clone(),
                closure: v.closure.clone(),
            })
            .unwrap_or_else(ExprInfo::plain),
        Expr::Unary { operand, .. } => {
            let info = check_expr(operand, ctx, vars, frozen_islands, diags);
            ExprInfo::with_sec(info.security)
        }
        Expr::Binary { op, left, right, span } => {
            let ls = check_expr(left, ctx, vars, frozen_islands, diags).security;
            let rs = check_expr(right, ctx, vars, frozen_islands, diags).security;
            if matches!(op, BinOp::Div | BinOp::Rem) {
                if ls == SecurityTag::Secret || rs == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값이 가변-시간 나눗셈/나머지(`/`, `%`) 연산에 유입되었습니다.".to_string(),
                        fix: "비밀값에는 상수-시간 비트 시프트/곱셈 역수를 사용하세요.".to_string(),
                    });
                }
                if let Expr::Int { value: 0, .. } = right.as_ref() {
                    diags.push(Diagnostic {
                        code: ERR_CONTRACT_REQ.to_string(),
                        id: "SN-SMT-DIV0".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "컴파일 타임에 상수 0으로 나누는 연산이 감지되었습니다.".to_string(),
                        fix: "제수가 0이 아님을 보장하거나 `requires { count > 0 }` 계약을 추가하세요.".to_string(),
                    });
                }
            }
            let sec = if ls == SecurityTag::Secret || rs == SecurityTag::Secret {
                SecurityTag::Secret
            } else if ls == SecurityTag::Tainted || rs == SecurityTag::Tainted {
                SecurityTag::Tainted
            } else {
                SecurityTag::Plain
            };
            ExprInfo::with_sec(sec)
        }
        Expr::Call { callee, args, span } => {
            let mut arg_secs = Vec::with_capacity(args.len());
            for a in args {
                arg_secs.push(check_expr(a, ctx, vars, frozen_islands, diags).security);
            }

            // 로컬 클로저 변수 호출인 경우 호출 시점 인자 보안 태그·동결 아일랜드로 재검증한다.
            if let Some(var_info) = vars.get(callee) {
                if let Some(sig) = &var_info.closure {
                    let has_sensitive_arg = arg_secs
                        .iter()
                        .any(|s| matches!(s, SecurityTag::Secret | SecurityTag::Tainted));
                    let ret_sec = if ctx.recheck_depth < MAX_VERIFY_CLOSURE_RECHECK_DEPTH
                        && (has_sensitive_arg || !frozen_islands.is_empty())
                    {
                        recheck_closure_call(sig, &arg_secs, *span, ctx, frozen_islands, diags)
                    } else {
                        sig.return_sec.clone()
                    };
                    return ExprInfo::with_sec(ret_sec);
                }
            }

            // 1) Secret<T> 출력 유출 차단 (E82) & 메모리 인덱스 타이밍 누설 차단 (E88)
            if (callee.starts_with("mem_get_") || callee.starts_with("mem_set_"))
                && arg_secs.get(1) == Some(&SecurityTag::Secret)
            {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "`Secret<T>` 기밀 값이 메모리 오프셋 인자로 `{}(...)`에 전달되어 캐시 타이밍 누설 위험이 있습니다.",
                        callee
                    ),
                    fix: "비밀값 기반 메모리 오프셋 대신 고정 스캔 + 비트마스크 선택을 사용하세요.".to_string(),
                });
            }
            if ctx.func.is_never_panics {
                if matches!(callee.as_str(), "panic" | "assert") {
                    diags.push(Diagnostic {
                        code: ERR_NEVER_PANICS.to_string(),
                        id: "SN-TOTAL-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "`#[never_panics]` 함수 `{}`에서 패닉 가능 함수 `{}`를 호출할 수 없습니다.",
                            ctx.func.name, callee
                        ),
                        fix: "`panic`/`assert` 호출을 제거하고 계약(`requires`/`prove`)으로 안전성을 증명하세요.".to_string(),
                    });
                } else if ctx.fn_effects.contains_key(callee) && !ctx.fn_never_panics.contains(callee.as_str()) {
                    diags.push(Diagnostic {
                        code: ERR_NEVER_PANICS.to_string(),
                        id: "SN-TOTAL-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "`#[never_panics]` 함수 `{}`는 `#[never_panics]`가 아닌 `{}`를 호출할 수 없습니다.",
                            ctx.func.name, callee
                        ),
                        fix: format!("피호출 함수 `{}`에 `#[never_panics]` 속성을 부여하세요.", callee),
                    });
                }
            }
            if ctx.func.is_total
                && ctx.fn_effects.contains_key(callee)
                && callee != &ctx.func.name
                && !ctx.fn_total.contains(callee.as_str())
            {
                diags.push(Diagnostic {
                    code: ERR_TOTAL.to_string(),
                    id: "SN-TOTAL-002".to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "`#[total]` 함수 `{}`는 `#[total]`이 아닌 `{}`를 호출할 수 없습니다.",
                        ctx.func.name, callee
                    ),
                    fix: format!("피호출 함수 `{}`에 `#[total]` 속성을 부여하세요.", callee),
                });
            }
            if matches!(
                callee.as_str(),
                "print_i64" | "print_i32" | "print_f64" | "print_str" | "println" | "sys_write_buf"
            ) {
                if arg_secs.iter().any(|s| *s == SecurityTag::Secret) {
                    diags.push(Diagnostic {
                        code: ERR_SECRET.to_string(),
                        id: "SN-SEC-002".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "`Secret<T>` 기밀 값이 출력 싱크 `{}(...)`로 유출되는 시도가 정적 차단되었습니다.",
                            callee
                        ),
                        fix: "비밀값(Secret)은 로그·표준출력으로 직접 출력하지 마세요.".to_string(),
                    });
                }
            }

            // 2) Tainted<T> 싱크 차단 (E81)
            if matches!(callee.as_str(), "dll_open" | "dll_sym" | "mem_alloc")
                && arg_secs.iter().any(|s| *s == SecurityTag::Tainted)
            {
                diags.push(Diagnostic {
                    code: ERR_TAINT.to_string(),
                    id: "SN-SEC-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "살균되지 않은 `Tainted<T>` 값이 민감한 싱크 `{}(...)`로 전달되었습니다.",
                        callee
                    ),
                    fix: "`sanitize_i32(...)`로 먼저 검증된 `Trusted<T>` 값을 전달하세요.".to_string(),
                });
            }

            // 3) OWN-ISLAND freeze() 이후 가변 할당 차단 (E91)
            if matches!(callee.as_str(), "freeze" | "island_freeze") {
                if let Some(Expr::Ident { name, .. }) = args.first() {
                    frozen_islands.insert(name.clone());
                }
            } else if matches!(callee.as_str(), "island_alloc" | "island_reset") {
                if let Some(Expr::Ident { name, .. }) = args.first() {
                    if frozen_islands.contains(name) {
                        diags.push(Diagnostic {
                            code: ERR_FROZEN_MUTATE.to_string(),
                            id: "E_OWN_FROZEN_MUTATE".to_string(),
                            line: span.line,
                            col: span.col,
                            message: format!(
                                "이미 동결(Frozen)된 아일랜드 `{}`에 `{}(...)` 가변 조작을 시도했습니다.",
                                name, callee
                            ),
                            fix: "Tier 4 `freeze()` 이후 아일랜드는 읽기 전용입니다. 동결 전에 할당을 완료하세요.".to_string(),
                        });
                    }
                }
            }

            // 4) 이펙트 검증 (E47 / E92)
            let needed = if let Some(&fe) = ctx.fn_effects.get(callee) {
                fe
            } else if ctx.extern_set.contains(callee.as_str()) {
                EFF_FFI
            } else {
                required_effect_for_builtin(callee)
            };

            let missing = needed & !ctx.func.effects_mask;
            if missing != 0 {
                if (missing & EFF_GC) != 0 {
                    diags.push(Diagnostic {
                        code: ERR_GC_EFFECT_MISSING.to_string(),
                        id: "E_OWN_GC_EFFECT_MISSING".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "함수 `{}`가 `effects {{ gc }}` 선언 없이 Tier 3 Micro-GC API `{}`를 호출했습니다.",
                            ctx.func.name, callee
                        ),
                        fix: "함수 시그니처에 `effects { ..., gc }`를 추가하세요.".to_string(),
                    });
                } else {
                    let mut names = Vec::new();
                    for bit in [EFF_IO, EFF_MEM, EFF_FFI, EFF_FS, EFF_NET, EFF_SHELL] {
                        if (missing & bit) != 0 {
                            names.push(effect_label(bit));
                        }
                    }
                    diags.push(Diagnostic {
                        code: ERR_EFFECT.to_string(),
                        id: "SN-EFF-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "함수 `{}`에서 선언되지 않은 이펙트({})가 필요한 `{}`를 호출했습니다.",
                            ctx.func.name,
                            names.join(", "),
                            callee
                        ),
                        fix: format!("함수 시그니처에 `effects {{ {} }}`를 선언하세요.", names.join(", ")),
                    });
                }
            }

            // 5) `dll_call*` 간접 콜백 경유 클로저 호출도 인자 보안 태그·동결 아일랜드로 재검증한다.
            if matches!(
                callee.as_str(),
                "dll_call0"
                    | "dll_call1"
                    | "dll_call2"
                    | "dll_call3"
                    | "dll_call4"
                    | "dll_call5"
                    | "dll_call6"
            ) {
                if let Some(Expr::Ident { name, .. }) = args.first() {
                    if let Some(sig) = vars.get(name).and_then(|v| v.closure.as_deref()) {
                        let rest_secs = &arg_secs[1..];
                        let has_sensitive = rest_secs
                            .iter()
                            .any(|s| matches!(s, SecurityTag::Secret | SecurityTag::Tainted));
                        let ret_sec = if ctx.recheck_depth < MAX_VERIFY_CLOSURE_RECHECK_DEPTH
                            && (has_sensitive || !frozen_islands.is_empty())
                        {
                            recheck_closure_call(sig, rest_secs, *span, ctx, frozen_islands, diags)
                        } else {
                            sig.return_sec.clone()
                        };
                        return ExprInfo::with_sec(ret_sec);
                    }
                }
            }

            if callee == "sanitize_i32" {
                ExprInfo::with_sec(SecurityTag::Trusted)
            } else {
                ExprInfo::plain()
            }
        }
        Expr::CallExpr { callee, args, span } => {
            let callee_info = check_expr(callee, ctx, vars, frozen_islands, diags);
            let mut arg_secs = Vec::with_capacity(args.len());
            for a in args {
                arg_secs.push(check_expr(a, ctx, vars, frozen_islands, diags).security);
            }
            if let Some(sig) = callee_info.closure {
                let has_sensitive_arg = arg_secs
                    .iter()
                    .any(|s| matches!(s, SecurityTag::Secret | SecurityTag::Tainted));
                let ret_sec = if ctx.recheck_depth < MAX_VERIFY_CLOSURE_RECHECK_DEPTH
                    && (has_sensitive_arg || !frozen_islands.is_empty())
                {
                    recheck_closure_call(&sig, &arg_secs, *span, ctx, frozen_islands, diags)
                } else {
                    sig.return_sec
                };
                return ExprInfo::with_sec(ret_sec);
            }
            ExprInfo::plain()
        }
        Expr::Field { obj, .. } => {
            let info = check_expr(obj, ctx, vars, frozen_islands, diags);
            ExprInfo::with_sec(info.security)
        }
        Expr::Index { obj, index, span } => {
            let idx_info = check_expr(index, ctx, vars, frozen_islands, diags);
            if idx_info.security == SecurityTag::Secret {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: "`Secret<T>` 기밀 값을 배열 인덱스로 사용할 수 없습니다 (캐시 타이밍 부채널 차단).".to_string(),
                    fix: "비밀값 인덱싱 대신 상수-시간 비트 마스크 선택을 사용하세요.".to_string(),
                });
            }
            let info = check_expr(obj, ctx, vars, frozen_islands, diags);
            ExprInfo::with_sec(info.security)
        }
        Expr::ArrayLit { items, .. } => {
            let mut agg = SecurityTag::Plain;
            for item in items {
                let s = check_expr(item, ctx, vars, frozen_islands, diags).security;
                if s == SecurityTag::Secret || s == SecurityTag::Tainted {
                    agg = merge_security(agg, s);
                }
            }
            ExprInfo::with_sec(agg)
        }
        Expr::StructLit { fields, .. } => {
            let mut agg = SecurityTag::Plain;
            for (_, v) in fields {
                let s = check_expr(v, ctx, vars, frozen_islands, diags).security;
                if s == SecurityTag::Secret || s == SecurityTag::Tainted {
                    agg = merge_security(agg, s);
                }
            }
            ExprInfo::with_sec(agg)
        }
        Expr::EnumLit { args, .. } => {
            let mut agg = SecurityTag::Plain;
            for a in args {
                let s = check_expr(a, ctx, vars, frozen_islands, diags).security;
                if s == SecurityTag::Secret || s == SecurityTag::Tainted {
                    agg = merge_security(agg, s);
                }
            }
            ExprInfo::with_sec(agg)
        }
        Expr::IfExpr { cond, then_branch, else_branch, span } => {
            let cinfo = check_expr(cond, ctx, vars, frozen_islands, diags);
            if cinfo.security == SecurityTag::Secret {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: "`Secret<T>` 기밀 값이 `if` 표현식 조건에 유입되었습니다.".to_string(),
                    fix: "비밀값 분기 대신 비트마스크 기반 상수-시간 선택을 사용하세요.".to_string(),
                });
            }
            let mut tv = vars.clone();
            let mut tf = frozen_islands.clone();
            let mut tl = Vec::new();
            let ts = check_stmts(then_branch, ctx, &mut tv, &mut tf, &mut tl, diags, true)
                .unwrap_or(SecurityTag::Plain);
            let mut ev = vars.clone();
            let mut ef = frozen_islands.clone();
            let mut el = Vec::new();
            let es = check_stmts(else_branch, ctx, &mut ev, &mut ef, &mut el, diags, true)
                .unwrap_or(SecurityTag::Plain);
            ExprInfo::with_sec(merge_security(ts, es))
        }
        Expr::Closure { params, param_types, body, .. } => {
            // 클로저 파라미터 바인딩과 본문 문장/표현식 전체를 정밀 재귀 검사한다.
            let mut closure_vars = vars.clone();
            for (idx, pname) in params.iter().enumerate() {
                let psec = param_types
                    .get(idx)
                    .and_then(|t| t.as_ref())
                    .map(|t| t.security.clone())
                    .unwrap_or(SecurityTag::Plain);
                closure_vars.insert(
                    pname.clone(),
                    VarInfo {
                        mutable: false,
                        security: psec,
                        closure: None,
                    },
                );
            }
            let mut closure_frozen = frozen_islands.clone();
            let mut closure_locks = Vec::new();
            let return_sec = check_stmts(body, ctx, &mut closure_vars, &mut closure_frozen, &mut closure_locks, diags, true)
                .unwrap_or(SecurityTag::Plain);

            let captured_vars: HashMap<String, (bool, SecurityTag)> = vars
                .iter()
                .map(|(k, v)| (k.clone(), (v.mutable, v.security.clone())))
                .collect();
            ExprInfo {
                security: SecurityTag::Plain,
                closure: Some(Box::new(ClosureSig {
                    params: params.clone(),
                    param_types: param_types.clone(),
                    body: body.clone(),
                    captured_vars,
                    return_sec,
                })),
            }
        }
    }
}
