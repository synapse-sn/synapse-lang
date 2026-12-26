//! Micro-TCB 정적 검증기 (`E45`, `E47`, `E72`, `E81`, `E82`, `E83`, `E86`, `E91`, `E92`)

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::config::*;

#[derive(Debug, Clone)]
struct VarInfo {
    mutable: bool,
    security: SecurityTag,
}

pub fn verify_program(prog: &Program, forbid_unsafe: bool) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut fn_effects: HashMap<String, u32> = HashMap::new();
    for f in &prog.functions {
        fn_effects.insert(f.name.clone(), f.effects_mask);
    }
    let extern_set: HashSet<&str> = prog.extern_fns.iter().map(String::as_str).collect();
    let mut enum_map: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in &prog.enums {
        enum_map.insert(
            e.name.as_str(),
            e.variants.iter().map(|(v, _)| v.as_str()).collect(),
        );
    }

    for f in &prog.functions {
        let mut vars: HashMap<String, VarInfo> = HashMap::new();
        for p in &f.params {
            vars.insert(
                p.name.clone(),
                VarInfo {
                    mutable: false,
                    security: p.ty.security.clone(),
                },
            );
        }
        let mut frozen_islands: HashSet<String> = HashSet::new();

        check_stmts(
            &f.body,
            f,
            forbid_unsafe,
            &fn_effects,
            &extern_set,
            &enum_map,
            &mut vars,
            &mut frozen_islands,
            &mut diags,
        );
    }

    diags
}

#[allow(clippy::too_many_arguments)]
fn check_stmts(
    stmts: &[Stmt],
    func: &FnDecl,
    forbid_unsafe: bool,
    fn_effects: &HashMap<String, u32>,
    extern_set: &HashSet<&str>,
    enum_map: &HashMap<&str, Vec<&str>>,
    vars: &mut HashMap<String, VarInfo>,
    frozen_islands: &mut HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for stmt in stmts {
        match stmt {
            Stmt::Let { name, mutable, ty, value, .. } => {
                let inferred_sec = check_expr(
                    value, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
                let declared_sec = ty
                    .as_ref()
                    .map(|t| t.security.clone())
                    .unwrap_or(SecurityTag::Plain);
                let final_sec = match (&declared_sec, &inferred_sec) {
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
                    },
                );
            }
            Stmt::Assign { name, value, span } => {
                let sec = check_expr(
                    value, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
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
                    if sec != SecurityTag::Plain {
                        info.security = sec;
                    }
                }
            }
            Stmt::FieldAssign { obj, value, span, .. } => {
                let _ = check_expr(
                    value, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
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
            Stmt::IndexAssign { obj, index, value, .. } => {
                let _ = check_expr(
                    index, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
                let _ = check_expr(
                    value, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
                let _ = obj;
            }
            Stmt::If { cond, then_body, else_body, .. } => {
                let _ = check_expr(
                    cond, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
                let mut then_vars = vars.clone();
                let mut then_frozen = frozen_islands.clone();
                check_stmts(
                    then_body, func, forbid_unsafe, fn_effects, extern_set, enum_map,
                    &mut then_vars, &mut then_frozen, diags,
                );
                let mut else_vars = vars.clone();
                let mut else_frozen = frozen_islands.clone();
                check_stmts(
                    else_body, func, forbid_unsafe, fn_effects, extern_set, enum_map,
                    &mut else_vars, &mut else_frozen, diags,
                );
            }
            Stmt::While { cond, invariant, body, .. } => {
                let _ = check_expr(
                    cond, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
                if let Some(inv) = invariant {
                    let _ = check_expr(
                        inv, func, fn_effects, extern_set, vars, frozen_islands, diags,
                    );
                }
                let mut loop_vars = vars.clone();
                let mut loop_frozen = frozen_islands.clone();
                check_stmts(
                    body, func, forbid_unsafe, fn_effects, extern_set, enum_map,
                    &mut loop_vars, &mut loop_frozen, diags,
                );
            }
            Stmt::Loop { body, .. }
            | Stmt::Defer { body, .. }
            | Stmt::Region { body, .. } => {
                let mut inner_vars = vars.clone();
                let mut inner_frozen = frozen_islands.clone();
                check_stmts(
                    body, func, forbid_unsafe, fn_effects, extern_set, enum_map,
                    &mut inner_vars, &mut inner_frozen, diags,
                );
            }
            Stmt::Unsafe { body, span } => {
                if forbid_unsafe {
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
                check_stmts(
                    body, func, forbid_unsafe, fn_effects, extern_set, enum_map,
                    &mut inner_vars, &mut inner_frozen, diags,
                );
            }
            Stmt::Match { subject, arms, span } => {
                let _ = check_expr(
                    subject, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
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
                                    VarInfo { mutable: false, security: SecurityTag::Plain },
                                );
                            }
                        }
                    }
                    let mut arm_frozen = frozen_islands.clone();
                    check_stmts(
                        &arm.body, func, forbid_unsafe, fn_effects, extern_set, enum_map,
                        &mut arm_vars, &mut arm_frozen, diags,
                    );
                }

                if !has_wildcard {
                    if let Some(ename) = matched_enum {
                        if let Some(all_vars) = enum_map.get(ename) {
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
            Stmt::Return { value: Some(v), .. } | Stmt::ExprStmt { expr: v, .. } => {
                let _ = check_expr(
                    v, func, fn_effects, extern_set, vars, frozen_islands, diags,
                );
            }
            Stmt::Return { value: None, .. }
            | Stmt::Break { .. }
            | Stmt::Continue { .. } => {}
        }
    }
}

fn required_effect_for_builtin(name: &str) -> u32 {
    match name {
        "print_i64" | "print_i32" | "print_f64" | "print_str" | "println" | "sys_write_buf" => {
            EFF_IO
        }
        "mem_alloc" | "mem_free" | "mem_get_i64" | "mem_set_i64" | "mem_get_u8"
        | "mem_set_u8" | "mem_get_f64" | "mem_set_f64" | "island_new" | "island_alloc"
        | "island_freeze" | "freeze" | "island_drop" | "island_reset"
        | "island_share_clone" | "island_share_release" | "island_stats_bytes" => EFF_MEM,
        "cslab_new" | "cslab_alloc" | "cslab_pin" | "cslab_unpin" | "cslab_collect_full"
        | "cslab_live_count" | "cslab_get_ptr" | "cslab_free" | "gcdom_new" => EFF_GC,
        "dll_open" | "dll_sym" | "dll_call0" | "dll_call1" | "dll_call2" | "dll_call3"
        | "dll_call6" => EFF_FFI,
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

fn check_expr(
    expr: &Expr,
    func: &FnDecl,
    fn_effects: &HashMap<String, u32>,
    extern_set: &HashSet<&str>,
    vars: &HashMap<String, VarInfo>,
    frozen_islands: &mut HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) -> SecurityTag {
    match expr {
        Expr::Int { .. } | Expr::Float { .. } | Expr::Bool { .. } | Expr::Str { .. } => {
            SecurityTag::Plain
        }
        Expr::Ident { name, .. } => vars
            .get(name)
            .map(|v| v.security.clone())
            .unwrap_or(SecurityTag::Plain),
        Expr::Unary { operand, .. } => {
            check_expr(operand, func, fn_effects, extern_set, vars, frozen_islands, diags)
        }
        Expr::Binary { op, left, right, span } => {
            let ls = check_expr(left, func, fn_effects, extern_set, vars, frozen_islands, diags);
            let rs = check_expr(right, func, fn_effects, extern_set, vars, frozen_islands, diags);
            if matches!(op, BinOp::Div | BinOp::Rem) {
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
            if ls == SecurityTag::Secret || rs == SecurityTag::Secret {
                SecurityTag::Secret
            } else if ls == SecurityTag::Tainted || rs == SecurityTag::Tainted {
                SecurityTag::Tainted
            } else {
                SecurityTag::Plain
            }
        }
        Expr::Call { callee, args, span } => {
            let mut arg_secs = Vec::with_capacity(args.len());
            for a in args {
                arg_secs.push(check_expr(
                    a, func, fn_effects, extern_set, vars, frozen_islands, diags,
                ));
            }

            // 1) Secret<T> 출력 유출 차단 (E82)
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
            let needed = if let Some(&fe) = fn_effects.get(callee) {
                fe
            } else if extern_set.contains(callee.as_str()) {
                EFF_FFI
            } else {
                required_effect_for_builtin(callee)
            };

            let missing = needed & !func.effects_mask;
            if missing != 0 {
                if (missing & EFF_GC) != 0 {
                    diags.push(Diagnostic {
                        code: ERR_GC_EFFECT_MISSING.to_string(),
                        id: "E_OWN_GC_EFFECT_MISSING".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "함수 `{}`가 `effects {{ gc }}` 선언 없이 Tier 3 Micro-GC API `{}`를 호출했습니다.",
                            func.name, callee
                        ),
                        fix: format!("함수 시그니처에 `effects {{ ..., gc }}`를 추가하세요."),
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
                            func.name,
                            names.join(", "),
                            callee
                        ),
                        fix: format!("함수 시그니처에 `effects {{ {} }}`를 선언하세요.", names.join(", ")),
                    });
                }
            }

            if callee == "sanitize_i32" {
                SecurityTag::Trusted
            } else {
                SecurityTag::Plain
            }
        }
        Expr::CallExpr { callee, args, .. } => {
            let _ = check_expr(callee, func, fn_effects, extern_set, vars, frozen_islands, diags);
            for a in args {
                let _ = check_expr(a, func, fn_effects, extern_set, vars, frozen_islands, diags);
            }
            SecurityTag::Plain
        }
        Expr::Field { obj, .. } => {
            check_expr(obj, func, fn_effects, extern_set, vars, frozen_islands, diags)
        }
        Expr::Index { obj, index, .. } => {
            let _ = check_expr(index, func, fn_effects, extern_set, vars, frozen_islands, diags);
            check_expr(obj, func, fn_effects, extern_set, vars, frozen_islands, diags)
        }
        Expr::ArrayLit { items, .. } => {
            for item in items {
                let _ = check_expr(item, func, fn_effects, extern_set, vars, frozen_islands, diags);
            }
            SecurityTag::Plain
        }
        Expr::StructLit { fields, .. } => {
            for (_, v) in fields {
                let _ = check_expr(v, func, fn_effects, extern_set, vars, frozen_islands, diags);
            }
            SecurityTag::Plain
        }
        Expr::EnumLit { args, .. } => {
            for a in args {
                let _ = check_expr(a, func, fn_effects, extern_set, vars, frozen_islands, diags);
            }
            SecurityTag::Plain
        }
        Expr::IfExpr { cond, then_branch, else_branch, .. } => {
            let _ = check_expr(cond, func, fn_effects, extern_set, vars, frozen_islands, diags);
            let mut tv = vars.clone();
            let mut tf = frozen_islands.clone();
            check_stmts(
                then_branch, func, false, fn_effects, extern_set, &HashMap::new(), &mut tv, &mut tf, diags,
            );
            let mut ev = vars.clone();
            let mut ef = frozen_islands.clone();
            check_stmts(
                else_branch, func, false, fn_effects, extern_set, &HashMap::new(), &mut ev, &mut ef, diags,
            );
            SecurityTag::Plain
        }
        Expr::Closure { .. } => SecurityTag::Plain,
    }
}
