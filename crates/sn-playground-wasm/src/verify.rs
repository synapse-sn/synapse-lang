//! Micro-TCB 정적 검증기 (`E45`, `E47`, `E71`, `E75`, `E76`, `E77`, `E81`, `E82`, `E83`, `E86`, `E88`, `E89`, `E91`, `E92`)
//! - 계약식(`requires`/`ensures`), 간접 호출(`CallExpr`/`FnRef`), 분기·루프 보안/동결/락 합류, 중첩 클로저까지 빈틈없이 검증

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::config::*;

#[derive(Debug, Clone)]
struct ClosureSig {
    params: Vec<String>,
    param_types: Vec<Option<TypeRef>>,
    body: Vec<Stmt>,
    captured_vars: HashMap<String, VarInfo>,
    return_sec: SecurityTag,
}

#[derive(Debug, Clone)]
struct VarInfo {
    mutable: bool,
    security: SecurityTag,
    closure: Option<Box<ClosureSig>>,
    fn_refs: HashSet<String>,
    struct_type: Option<String>,
    moved: bool,
    ref_local: Option<String>,
    is_float: bool,
}

#[derive(Debug, Clone)]
struct ExprInfo {
    security: SecurityTag,
    closure: Option<Box<ClosureSig>>,
    fn_refs: HashSet<String>,
    struct_type: Option<String>,
    ref_local: Option<String>,
    is_float: bool,
}

impl ExprInfo {
    fn plain() -> Self {
        Self {
            security: SecurityTag::Plain,
            closure: None,
            fn_refs: HashSet::new(),
            struct_type: None,
            ref_local: None,
            is_float: false,
        }
    }

    fn with_sec(security: SecurityTag) -> Self {
        Self {
            security,
            closure: None,
            fn_refs: HashSet::new(),
            struct_type: None,
            ref_local: None,
            is_float: false,
        }
    }
}

#[derive(Clone, Copy)]
struct VerifyCtx<'a> {
    func: &'a FnDecl,
    forbid_unsafe: bool,
    fn_effects: &'a HashMap<String, u32>,
    fn_ret_sec: &'a HashMap<String, SecurityTag>,
    fn_param_secs: &'a HashMap<String, Vec<SecurityTag>>,
    fn_never_panics: &'a HashSet<&'a str>,
    fn_total: &'a HashSet<&'a str>,
    extern_set: &'a HashSet<&'a str>,
    enum_map: &'a HashMap<&'a str, Vec<&'a str>>,
    nonzero_vars: &'a HashSet<String>,
    recheck_depth: usize,
    budget: &'a Cell<usize>,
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

fn join_vars(base: &mut HashMap<String, VarInfo>, branch: &HashMap<String, VarInfo>) {
    for (k, bv) in branch {
        if let Some(cur) = base.get_mut(k) {
            cur.security = merge_security(cur.security.clone(), bv.security.clone());
            for fr in &bv.fn_refs {
                cur.fn_refs.insert(fr.clone());
            }
            if cur.closure.is_none() {
                cur.closure = bv.closure.clone();
            }
            if bv.moved {
                cur.moved = true;
            }
            if cur.ref_local.is_none() && bv.ref_local.is_some() {
                cur.ref_local = bv.ref_local.clone();
            }
            if bv.is_float {
                cur.is_float = true;
            }
        }
    }
}

fn join_locks(a: &[i64], b: &[i64]) -> Vec<i64> {
    match (a.last(), b.last()) {
        (Some(&ta), Some(&tb)) => {
            if tb < ta {
                b.to_vec()
            } else {
                a.to_vec()
            }
        }
        (Some(_), None) => a.to_vec(),
        (None, Some(_)) => b.to_vec(),
        (None, None) => Vec::new(),
    }
}

fn collect_nonzero_from_expr(expr: &Expr, out: &mut HashSet<String>) {
    match expr {
        Expr::Binary { op: BinOp::And, left, right, .. } => {
            collect_nonzero_from_expr(left, out);
            collect_nonzero_from_expr(right, out);
        }
        Expr::Binary { op, left, right, .. } => {
            match (op, left.as_ref(), right.as_ref()) {
                (BinOp::Ne, Expr::Ident { name, .. }, Expr::Int { value: 0, .. })
                | (BinOp::Ne, Expr::Int { value: 0, .. }, Expr::Ident { name, .. }) => {
                    out.insert(name.clone());
                }
                (BinOp::Gt, Expr::Ident { name, .. }, Expr::Int { value, .. }) if *value >= 0 => {
                    out.insert(name.clone());
                }
                (BinOp::Ge, Expr::Ident { name, .. }, Expr::Int { value, .. }) if *value > 0 => {
                    out.insert(name.clone());
                }
                (BinOp::Lt, Expr::Ident { name, .. }, Expr::Int { value, .. }) if *value <= 0 => {
                    out.insert(name.clone());
                }
                (BinOp::Le, Expr::Ident { name, .. }, Expr::Int { value, .. }) if *value < 0 => {
                    out.insert(name.clone());
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn eval_const_int(expr: &Expr) -> Option<i64> {
    match expr {
        Expr::Int { value, .. } => Some(*value),
        Expr::Unary { op: UnaryOp::Neg, operand, .. } => eval_const_int(operand)?.checked_neg(),
        Expr::Binary { op, left, right, .. } => {
            let l = eval_const_int(left)?;
            let r = eval_const_int(right)?;
            match op {
                BinOp::Add => l.checked_add(r),
                BinOp::Sub => l.checked_sub(r),
                BinOp::Mul => l.checked_mul(r),
                BinOp::Div if r != 0 => l.checked_div(r),
                BinOp::Rem if r != 0 => l.checked_rem(r),
                _ => None,
            }
        }
        _ => None,
    }
}

fn eval_const_bool(expr: &Expr) -> Option<bool> {
    match expr {
        Expr::Bool { value, .. } => Some(*value),
        Expr::Int { value, .. } => Some(*value != 0),
        Expr::Unary { op: UnaryOp::Not, operand, .. } => Some(!eval_const_bool(operand)?),
        Expr::Binary { op, left, right, .. } => match op {
            BinOp::And => Some(eval_const_bool(left)? && eval_const_bool(right)?),
            BinOp::Or => Some(eval_const_bool(left)? || eval_const_bool(right)?),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let l = eval_const_int(left)?;
                let r = eval_const_int(right)?;
                Some(match op {
                    BinOp::Eq => l == r,
                    BinOp::Ne => l != r,
                    BinOp::Lt => l < r,
                    BinOp::Le => l <= r,
                    BinOp::Gt => l > r,
                    BinOp::Ge => l >= r,
                    _ => unreachable!(),
                })
            }
            _ => None,
        },
        _ => None,
    }
}

/// 루프 본문에서 특정 변수의 단조 변경 방향을 계산한다 (0=불변, 1=증가, -1=감소, -3=양수전용 나누기 감소, -2=비단조).
fn body_var_dir(stmts: &[Stmt], var: &str) -> i32 {
    let mut dir = 0i32;
    for s in stmts {
        match s {
            Stmt::Assign { name, value, .. } if name == var => {
                let d1 = match value {
                    Expr::Binary { op, left, right, .. } => match (left.as_ref(), right.as_ref()) {
                        (Expr::Ident { name: ln, .. }, Expr::Int { value: kv, .. }) if ln == var => {
                            match op {
                                BinOp::Add if *kv > 0 => 1,
                                BinOp::Sub if *kv > 0 => -1,
                                BinOp::Div if *kv >= 2 => -3,
                                _ => -2,
                            }
                        }
                        _ => -2,
                    },
                    _ => -2,
                };
                if d1 == -2 {
                    return -2;
                }
                if dir == 0 {
                    dir = d1;
                } else if dir != d1 {
                    if (dir == -1 && d1 == -3) || (dir == -3 && d1 == -1) {
                        dir = -3;
                    } else {
                        return -2;
                    }
                }
            }
            Stmt::If { then_body, else_body, .. } => {
                let dt = body_var_dir(then_body, var);
                let de = body_var_dir(else_body, var);
                if dt == -2 || de == -2 {
                    return -2;
                }
                if dt == 0 && de == 0 {
                    continue;
                }
                if dt != de {
                    return -2;
                }
                let d1 = dt;
                if d1 != 0 {
                    if dir == 0 {
                        dir = d1;
                    } else if dir != d1 {
                        return -2;
                    }
                }
            }
            Stmt::While { body, .. }
            | Stmt::Loop { body, .. }
            | Stmt::Region { body, .. }
            | Stmt::Unsafe { body, .. } => {
                let di = body_var_dir(body, var);
                if di != 0 {
                    return -2;
                }
            }
            _ => {}
        }
    }
    dir
}

fn cond_strictly_positive_var(cond: &Expr, var: &str) -> bool {
    match cond {
        Expr::Binary { op: BinOp::And, left, right, .. } => {
            cond_strictly_positive_var(left, var) || cond_strictly_positive_var(right, var)
        }
        Expr::Binary { op, left, right, .. } => match (op, left.as_ref(), right.as_ref()) {
            (BinOp::Gt, Expr::Ident { name, .. }, Expr::Int { value, .. }) if name == var => *value >= 0,
            (BinOp::Ge, Expr::Ident { name, .. }, Expr::Int { value, .. }) if name == var => *value >= 1,
            (BinOp::Lt, Expr::Int { value, .. }, Expr::Ident { name, .. }) if name == var => *value >= 0,
            (BinOp::Le, Expr::Int { value, .. }, Expr::Ident { name, .. }) if name == var => *value >= 1,
            _ => false,
        },
        _ => false,
    }
}

fn cond_lower_bounds_var(cond: &Expr, var: &str, body: &[Stmt]) -> bool {
    match cond {
        Expr::Binary { op: BinOp::And, left, right, .. } => {
            cond_lower_bounds_var(left, var, body) || cond_lower_bounds_var(right, var, body)
        }
        Expr::Binary { op, left, right, .. } => match (op, left.as_ref(), right.as_ref()) {
            (BinOp::Gt | BinOp::Ge, Expr::Ident { name, .. }, rhs) if name == var => match rhs {
                Expr::Int { .. } => true,
                Expr::Ident { name: bn, .. } => body_var_dir(body, bn) == 0,
                _ => false,
            },
            (BinOp::Lt | BinOp::Le, lhs, Expr::Ident { name, .. }) if name == var => match lhs {
                Expr::Int { .. } => true,
                Expr::Ident { name: bn, .. } => body_var_dir(body, bn) == 0,
                _ => false,
            },
            _ => false,
        },
        _ => false,
    }
}

fn cond_bounds_diff(cond: &Expr, a: &str, b: &str) -> bool {
    match cond {
        Expr::Binary { op: BinOp::And, left, right, .. } => {
            cond_bounds_diff(left, a, b) || cond_bounds_diff(right, a, b)
        }
        Expr::Binary { op, left, right, .. } => match (op, left.as_ref(), right.as_ref()) {
            (BinOp::Gt | BinOp::Ge, Expr::Ident { name: ln, .. }, Expr::Ident { name: rn, .. }) => {
                ln == a && rn == b
            }
            (BinOp::Lt | BinOp::Le, Expr::Ident { name: ln, .. }, Expr::Ident { name: rn, .. }) => {
                ln == b && rn == a
            }
            _ => false,
        },
        _ => false,
    }
}

fn check_while_decreases_sound(cond: &Expr, dec: &Expr, body: &[Stmt]) -> bool {
    match dec {
        Expr::Ident { name, .. } => {
            let d = body_var_dir(body, name);
            if d == -1 {
                cond_lower_bounds_var(cond, name, body)
            } else if d == -3 {
                cond_strictly_positive_var(cond, name)
            } else {
                false
            }
        }
        Expr::Binary { op: BinOp::Sub, left, right, .. } => {
            if let (Expr::Ident { name: a, .. }, Expr::Ident { name: b, .. }) =
                (left.as_ref(), right.as_ref())
            {
                let da = body_var_dir(body, a);
                let db = body_var_dir(body, b);
                let dec_ok = (da == -1 && (db == 0 || db == 1))
                    || (da == -3 && (db == 0 || db == 1) && cond_strictly_positive_var(cond, a))
                    || (db == 1 && (da == 0 || da == -1));
                dec_ok && cond_bounds_diff(cond, a, b)
            } else {
                false
            }
        }
        _ => false,
    }
}

pub fn verify_program(prog: &Program, forbid_unsafe: bool) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut fn_effects: HashMap<String, u32> = HashMap::new();
    let mut fn_ret_sec: HashMap<String, SecurityTag> = HashMap::new();
    let mut fn_param_secs: HashMap<String, Vec<SecurityTag>> = HashMap::new();
    let mut fn_never_panics: HashSet<&str> = HashSet::new();
    let mut fn_total: HashSet<&str> = HashSet::new();

    for f in &prog.functions {
        fn_effects.insert(f.name.clone(), f.effects_mask);
        fn_ret_sec.insert(
            f.name.clone(),
            f.ret_ty
                .as_ref()
                .map(|t| t.security.clone())
                .unwrap_or(SecurityTag::Plain),
        );
        fn_param_secs.insert(
            f.name.clone(),
            f.params.iter().map(|p| p.ty.security.clone()).collect(),
        );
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

    // 최상위 `const` 초기식도 순수 컨텍스트로 정적 검사하고 결과를 모든 함수 스코프로 전파한다.
    let mut const_vars: HashMap<String, VarInfo> = HashMap::new();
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
        let empty_nz = HashSet::new();
        let const_budget = Cell::new(50_000usize);
        let const_ctx = VerifyCtx {
            func: &const_fn,
            forbid_unsafe,
            fn_effects: &fn_effects,
            fn_ret_sec: &fn_ret_sec,
            fn_param_secs: &fn_param_secs,
            fn_never_panics: &fn_never_panics,
            fn_total: &fn_total,
            extern_set: &extern_set,
            enum_map: &enum_map,
            nonzero_vars: &empty_nz,
            recheck_depth: 0,
            budget: &const_budget,
        };
        let mut const_frozen: HashSet<String> = HashSet::new();
        let mut const_locks: Vec<i64> = Vec::new();
        for c in &prog.consts {
            let info = check_expr(
                &c.value,
                &const_ctx,
                &mut const_vars.clone(),
                &mut const_frozen,
                &mut const_locks,
                &mut diags,
            );
            const_vars.insert(
                c.name.clone(),
                VarInfo {
                    mutable: false,
                    security: info.security,
                    closure: info.closure,
                    fn_refs: info.fn_refs,
                    struct_type: info.struct_type,
                    moved: false,
                    ref_local: None,
                    is_float: info.is_float,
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
        let mut vars = const_vars.clone();
        for p in &f.params {
            let clean_ty = p.ty.name.trim_start_matches("&mut ").trim_start_matches('&');
            let is_float = clean_ty == "f64" || clean_ty == "f32";
            let st = if clean_ty != "i64"
                && clean_ty != "i32"
                && clean_ty != "f64"
                && clean_ty != "f32"
                && clean_ty != "bool"
                && clean_ty != "str"
            {
                Some(clean_ty.to_string())
            } else {
                None
            };
            vars.insert(
                p.name.clone(),
                VarInfo {
                    mutable: p.mutable,
                    security: p.ty.security.clone(),
                    closure: None,
                    fn_refs: HashSet::new(),
                    struct_type: st,
                    moved: false,
                    ref_local: None,
                    is_float,
                },
            );
        }
        let mut nz_vars = HashSet::new();
        for req in &f.requires {
            collect_nonzero_from_expr(req, &mut nz_vars);
        }

        let mut frozen_islands: HashSet<String> = HashSet::new();
        let mut held_locks: Vec<i64> = Vec::new();
        let verify_budget = Cell::new(50_000usize);
        let ctx = VerifyCtx {
            func: f,
            forbid_unsafe,
            fn_effects: &fn_effects,
            fn_ret_sec: &fn_ret_sec,
            fn_param_secs: &fn_param_secs,
            fn_never_panics: &fn_never_panics,
            fn_total: &fn_total,
            extern_set: &extern_set,
            enum_map: &enum_map,
            nonzero_vars: &nz_vars,
            recheck_depth: 0,
            budget: &verify_budget,
        };

        // 계약식(`requires` / `ensures`)도 정적 검증하여 계약 내부 우회를 완전 차단한다.
        for req in &f.requires {
            let mut req_frozen = frozen_islands.clone();
            let mut req_locks = Vec::new();
            let mut req_vars = vars.clone();
            let _ = check_expr(req, &ctx, &mut req_vars, &mut req_frozen, &mut req_locks, &mut diags);
        }
        if !f.ensures.is_empty() {
            let mut ens_vars = vars.clone();
            let rsec = f
                .ret_ty
                .as_ref()
                .map(|t| t.security.clone())
                .unwrap_or(SecurityTag::Plain);
            ens_vars.insert(
                "result".to_string(),
                VarInfo {
                    mutable: false,
                    security: rsec,
                    closure: None,
                    fn_refs: HashSet::new(),
                    struct_type: None,
                    moved: false,
                    ref_local: None,
                    is_float: f.ret_ty.as_ref().is_some_and(|t| t.name == "f64" || t.name == "f32"),
                },
            );
            for ens in &f.ensures {
                let mut ens_frozen = frozen_islands.clone();
                let mut ens_locks = Vec::new();
                let _ = check_expr(ens, &ctx, &mut ens_vars, &mut ens_frozen, &mut ens_locks, &mut diags);
            }
        }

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

fn check_leveled_lock_direct(
    callee: &str,
    args: &[Expr],
    span: Span,
    held_locks: &mut Vec<i64>,
    diags: &mut Vec<Diagnostic>,
) {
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
        match args.get(1) {
            Some(Expr::Int { value: lvl, .. }) => {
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
            _ => {
                diags.push(Diagnostic {
                    code: ERR_DEADLOCK.to_string(),
                    id: "SN-DEADLOCK-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: "`lock_release_level`의 2번째 인자(레벨)는 컴파일 타임 정수 상수여야 합니다.".to_string(),
                    fix: "고정 정수 레벨(예: `lock_release_level(lk, 10)`)을 지정하세요.".to_string(),
                });
            }
        }
    }
}

fn check_callee_policies(
    callee: &str,
    arg_secs: &[SecurityTag],
    span: Span,
    ctx: &VerifyCtx<'_>,
    diags: &mut Vec<Diagnostic>,
) -> SecurityTag {
    // 1) #[never_panics] / #[total] 정책 검증
    if ctx.func.is_never_panics {
        if matches!(callee, "panic" | "assert") {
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
        } else if ctx.fn_effects.contains_key(callee) && !ctx.fn_never_panics.contains(callee) {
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
    if ctx.func.is_total && ctx.fn_effects.contains_key(callee) {
        if callee == ctx.func.name {
            diags.push(Diagnostic {
                code: ERR_TOTAL.to_string(),
                id: "SN-TOTAL-002".to_string(),
                line: span.line,
                col: span.col,
                message: format!(
                    "`#[total]` 함수 `{}`의 무제한 자기 재귀는 종료성을 보장할 수 없습니다.",
                    ctx.func.name
                ),
                fix: "유계 `while ... decreases { ... }` 반복문으로 전환하세요.".to_string(),
            });
        } else if !ctx.fn_total.contains(callee) {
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
    }

    // 2) 사용자 함수 파라미터 Tainted 전달 차단 (E81)
    if let Some(psecs) = ctx.fn_param_secs.get(callee) {
        for (i, asec) in arg_secs.iter().enumerate() {
            let psec = psecs.get(i).cloned().unwrap_or(SecurityTag::Plain);
            if *asec == SecurityTag::Tainted && psec != SecurityTag::Tainted {
                diags.push(Diagnostic {
                    code: ERR_TAINT.to_string(),
                    id: "SN-SEC-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "살균되지 않은 `Tainted<T>` 값을 `{}`의 비-Tainted 파라미터(#{})에 전달할 수 없습니다.",
                        callee,
                        i + 1
                    ),
                    fix: "`sanitize_i32(...)`로 살균된 `Trusted<T>` 값을 전달하세요.".to_string(),
                });
            }
        }
    }

    // 3) 이펙트 검증 (E47 / E92)
    let needed = if let Some(&fe) = ctx.fn_effects.get(callee) {
        fe
    } else if ctx.extern_set.contains(callee) {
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

    // 4) 반환 보안 태그 계산 (Secret/Tainted 무음 세탁 방지!)
    if callee == "sanitize_i32" {
        if arg_secs.contains(&SecurityTag::Secret) {
            return SecurityTag::Secret;
        }
        return SecurityTag::Trusted;
    }
    if let Some(rsec) = ctx.fn_ret_sec.get(callee) {
        let mut out = rsec.clone();
        if arg_secs.contains(&SecurityTag::Secret) {
            out = merge_security(out, SecurityTag::Secret);
        }
        return out;
    }
    // 순수/연산 내장함수 호출은 인자의 Secret/Tainted 태그를 보존한다.
    let mut agg = SecurityTag::Plain;
    for s in arg_secs {
        if *s == SecurityTag::Secret || *s == SecurityTag::Tainted {
            agg = merge_security(agg, s.clone());
        }
    }
    agg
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
                let val_info = check_expr(value, ctx, vars, frozen_islands, held_locks, diags);
                let declared_sec = ty
                    .as_ref()
                    .map(|t| t.security.clone())
                    .unwrap_or(SecurityTag::Plain);
                if declared_sec != SecurityTag::Tainted && val_info.security == SecurityTag::Tainted && ty.is_some() {
                    diags.push(Diagnostic {
                        code: ERR_TAINT.to_string(),
                        id: "SN-SEC-001".to_string(),
                        line: value.span().line,
                        col: value.span().col,
                        message: format!(
                            "오염된(Tainted) 값을 검증 없이 비-Tainted 바인딩 '{}'에 대입할 수 없습니다.",
                            name
                        ),
                        fix: "`sanitize_i32(val, min, max)` 같은 살균 함수를 거쳐 Trusted<T>로 승격하세요.".to_string(),
                    });
                }
                // Secret<T>는 어떤 명시적 타입(`Trusted<i64>`, `i64`)으로도 다운그레이드될 수 없다!
                let final_sec = merge_security(declared_sec, val_info.security);
                let struct_type = ty
                    .as_ref()
                    .map(|t| t.name.clone())
                    .or(val_info.struct_type);
                let is_float = ty
                    .as_ref()
                    .is_some_and(|t| t.name == "f64" || t.name == "f32")
                    || val_info.is_float;
                vars.insert(
                    name.clone(),
                    VarInfo {
                        mutable: *mutable,
                        security: final_sec,
                        closure: val_info.closure,
                        fn_refs: val_info.fn_refs,
                        struct_type,
                        moved: false,
                        ref_local: val_info.ref_local,
                        is_float,
                    },
                );
            }
            Stmt::LetTuple { names, value, .. } => {
                let val_info = check_expr(value, ctx, vars, frozen_islands, held_locks, diags);
                for (n, m) in names {
                    if n == "_" { continue; }
                    vars.insert(
                        n.clone(),
                        VarInfo {
                            mutable: *m,
                            security: val_info.security.clone(),
                            closure: None,
                            fn_refs: val_info.fn_refs.clone(),
                            struct_type: None,
                            moved: false,
                            ref_local: None,
                            is_float: false,
                        },
                    );
                }
            }
            Stmt::Assign { name, value, span } => {
                let val_info = check_expr(value, ctx, vars, frozen_islands, held_locks, diags);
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
                    }
                    info.security = merge_security(info.security.clone(), val_info.security);
                    info.closure = val_info.closure;
                    info.fn_refs = val_info.fn_refs;
                    info.moved = false;
                    info.ref_local = val_info.ref_local;
                }
            }
            Stmt::FieldAssign { obj, value, span, .. } => {
                let val_info = check_expr(value, ctx, vars, frozen_islands, held_locks, diags);
                if let Some(info) = vars.get_mut(obj) {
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
                    info.security = merge_security(info.security.clone(), val_info.security);
                    for fr in val_info.fn_refs {
                        info.fn_refs.insert(fr);
                    }
                }
            }
            Stmt::IndexAssign { obj, index, value, span } => {
                let idx_info = check_expr(index, ctx, vars, frozen_islands, held_locks, diags);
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
                let val_info = check_expr(value, ctx, vars, frozen_islands, held_locks, diags);
                if let Some(info) = vars.get_mut(obj) {
                    if !info.mutable {
                        diags.push(Diagnostic {
                            code: ERR_MUT.to_string(),
                            id: "SN-MUT-001".to_string(),
                            line: span.line,
                            col: span.col,
                            message: format!("불변 배열 '{}'의 원소를 수정할 수 없습니다.", obj),
                            fix: format!("`let mut {} = ...;`로 가변 선언하세요.", obj),
                        });
                    }
                    if info.security == SecurityTag::Secret {
                        diags.push(Diagnostic {
                            code: ERR_CONSTANT_TIME.to_string(),
                            id: "SN-CT-001".to_string(),
                            line: span.line,
                            col: span.col,
                            message: "`Secret<T>` 기본 포인터에 대한 배열 쓰기는 캐시 타이밍 부채널이 노출됩니다.".to_string(),
                            fix: "비밀값 포인터 기반 인덱싱 대신 상수-시간 비트 마스크 선택을 사용하세요.".to_string(),
                        });
                    }
                    info.security = merge_security(info.security.clone(), val_info.security);
                    for fr in val_info.fn_refs {
                        info.fn_refs.insert(fr);
                    }
                }
            }
            Stmt::DerefAssign { target, value, .. } => {
                let _ = check_expr(target, ctx, vars, frozen_islands, held_locks, diags);
                let _ = check_expr(value, ctx, vars, frozen_islands, held_locks, diags);
            }
            Stmt::For { var, start, end, body, span, .. } => {
                let sinfo = check_expr(start, ctx, vars, frozen_islands, held_locks, diags);
                let einfo = check_expr(end, ctx, vars, frozen_islands, held_locks, diags);
                if sinfo.security == SecurityTag::Secret || einfo.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값이 `for` 루프 경계에 유입되어 타이밍 누설 위험이 있습니다.".to_string(),
                        fix: "고정 상수 루프 경계를 사용하고 내부에서 상수-시간 마스크를 적용하세요.".to_string(),
                    });
                }
                let mut loop_vars = vars.clone();
                loop_vars.insert(
                    var.clone(),
                    VarInfo {
                        mutable: true,
                        security: merge_security(sinfo.security, einfo.security),
                        closure: None,
                        fn_refs: HashSet::new(),
                        struct_type: None,
                        moved: false,
                        ref_local: None,
                        is_float: false,
                    },
                );
                let mut loop_frozen = frozen_islands.clone();
                let mut loop_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut loop_vars, &mut loop_frozen, &mut loop_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                join_vars(vars, &loop_vars);
                frozen_islands.extend(loop_frozen);
                *held_locks = join_locks(held_locks, &loop_locks);
            }
            Stmt::ForIn { var, var2, iter, body, span } => {
                let iinfo = check_expr(iter, ctx, vars, frozen_islands, held_locks, diags);
                if iinfo.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값이 `for ... in` 이터레이터에 유입되었습니다.".to_string(),
                        fix: "고정 상수 반복과 상수-시간 마스크를 사용하세요.".to_string(),
                    });
                }
                let mut loop_vars = vars.clone();
                loop_vars.insert(
                    var.clone(),
                    VarInfo {
                        mutable: true,
                        security: iinfo.security.clone(),
                        closure: None,
                        fn_refs: HashSet::new(),
                        struct_type: None,
                        moved: false,
                        ref_local: None,
                        is_float: false,
                    },
                );
                if let Some(v2) = var2 {
                    loop_vars.insert(
                        v2.clone(),
                        VarInfo {
                            mutable: true,
                            security: iinfo.security.clone(),
                            closure: None,
                            fn_refs: HashSet::new(),
                            struct_type: None,
                            moved: false,
                            ref_local: None,
                            is_float: false,
                        },
                    );
                }
                let mut loop_frozen = frozen_islands.clone();
                let mut loop_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut loop_vars, &mut loop_frozen, &mut loop_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                join_vars(vars, &loop_vars);
                frozen_islands.extend(loop_frozen);
                *held_locks = join_locks(held_locks, &loop_locks);
            }
            Stmt::If { cond, then_body, else_body, span } => {
                let cinfo = check_expr(cond, ctx, vars, frozen_islands, held_locks, diags);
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
                let mut then_nz = ctx.nonzero_vars.clone();
                collect_nonzero_from_expr(cond, &mut then_nz);
                let then_ctx = VerifyCtx { nonzero_vars: &then_nz, ..*ctx };
                let mut then_vars = vars.clone();
                let mut then_frozen = frozen_islands.clone();
                let mut then_locks = held_locks.clone();
                if let Some(s) = check_stmts(
                    then_body,
                    &then_ctx,
                    &mut then_vars,
                    &mut then_frozen,
                    &mut then_locks,
                    diags,
                    false,
                ) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                let mut else_vars = vars.clone();
                let mut else_frozen = frozen_islands.clone();
                let mut else_locks = held_locks.clone();
                if let Some(s) = check_stmts(
                    else_body,
                    ctx,
                    &mut else_vars,
                    &mut else_frozen,
                    &mut else_locks,
                    diags,
                    false,
                ) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                // 분기 변이 합류 (Secret/Tainted/FnRef/Frozen/Lock 보수적 합집합!)
                join_vars(vars, &then_vars);
                join_vars(vars, &else_vars);
                frozen_islands.extend(then_frozen);
                frozen_islands.extend(else_frozen);
                *held_locks = join_locks(&then_locks, &else_locks);
            }
            Stmt::While { cond, invariant, decreases, body, span } => {
                let cinfo = check_expr(cond, ctx, vars, frozen_islands, held_locks, diags);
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
                    let _ = check_expr(inv, ctx, vars, frozen_islands, held_locks, diags);
                }
                if let Some(dec) = decreases {
                    let _ = check_expr(dec, ctx, vars, frozen_islands, held_locks, diags);
                    if ctx.func.is_total && !check_while_decreases_sound(cond, dec, body) {
                        diags.push(Diagnostic {
                            code: ERR_TOTAL.to_string(),
                            id: "SN-TOTAL-002".to_string(),
                            line: span.line,
                            col: span.col,
                            message: "`#[total]` 루프의 `decreases { ... }` 척도가 엄격 감소하거나 하한 유계됨을 증명할 수 없습니다.".to_string(),
                            fix: "루프 조건으로 하한이 유계된 변수가 매 반복마다 엄격 감소하도록 작성하세요 (예: `while i > 0 decreases { i } { i = i - 1; }`).".to_string(),
                        });
                    }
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
                let mut loop_nz = ctx.nonzero_vars.clone();
                collect_nonzero_from_expr(cond, &mut loop_nz);
                let loop_ctx = VerifyCtx { nonzero_vars: &loop_nz, ..*ctx };
                let mut loop_vars = vars.clone();
                let mut loop_frozen = frozen_islands.clone();
                let mut loop_locks = held_locks.clone();
                if let Some(s) = check_stmts(
                    body,
                    &loop_ctx,
                    &mut loop_vars,
                    &mut loop_frozen,
                    &mut loop_locks,
                    diags,
                    false,
                ) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                join_vars(vars, &loop_vars);
                frozen_islands.extend(loop_frozen);
                *held_locks = join_locks(held_locks, &loop_locks);
            }
            Stmt::Prove { expr, span } => {
                let _ = check_expr(expr, ctx, vars, frozen_islands, held_locks, diags);
                if eval_const_bool(expr) == Some(false) {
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
                join_vars(vars, &inner_vars);
                frozen_islands.extend(inner_frozen);
                *held_locks = join_locks(held_locks, &inner_locks);
            }
            Stmt::Region { body, .. } => {
                let mut inner_vars = vars.clone();
                let mut inner_frozen = frozen_islands.clone();
                let mut inner_locks = held_locks.clone();
                if let Some(s) = check_stmts(body, ctx, &mut inner_vars, &mut inner_frozen, &mut inner_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
                join_vars(vars, &inner_vars);
                frozen_islands.extend(inner_frozen);
                *held_locks = inner_locks;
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
                join_vars(vars, &inner_vars);
                frozen_islands.extend(inner_frozen);
                *held_locks = inner_locks;
            }
            Stmt::Match { subject, arms, span } => {
                if let Some(s) = check_match_common(subject, arms, *span, ctx, vars, frozen_islands, held_locks, diags, false) {
                    combine_ret_sec(&mut ret_sec, s);
                }
            }
            Stmt::Return { value: Some(v), span } => {
                let info = check_expr(v, ctx, vars, frozen_islands, held_locks, diags);
                if let Some(ref lname) = info.ref_local {
                    diags.push(Diagnostic {
                        code: ERR_DANGLING_REF.to_string(),
                        id: "SN-LIFE-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "함수 지역 변수 `{}`에 대한 참조(`&{}`)는 함수 종료 후 댕글링 포인터가 되므로 반환할 수 없습니다.",
                            lname, lname
                        ),
                        fix: "참조 대신 값을 직접 반환하거나 호출자가 소유한 버퍼/아일랜드에 저장하세요.".to_string(),
                    });
                }
                combine_ret_sec(&mut ret_sec, info.security);
            }
            Stmt::Return { value: None, .. } => {
                combine_ret_sec(&mut ret_sec, SecurityTag::Plain);
            }
            Stmt::ExprStmt { expr: v, .. } => {
                let info = check_expr(v, ctx, vars, frozen_islands, held_locks, diags);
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
        "mem_alloc" | "mem_free" | "mem_freeze_ro" | "mem_get_i64" | "mem_set_i64" | "mem_get_u8"
        | "mem_set_u8" | "mem_get_f64" | "mem_set_f64" | "island_new" | "island_alloc"
        | "island_freeze" | "freeze" | "island_drop" | "island_reset"
        | "island_share_clone" | "island_share_release" | "island_stats_bytes"
        | "memfs_new" | "memfs_put" | "memfs_write_cstr" | "memfs_exists" | "memfs_get"
        | "memfs_free" | "prov_new" | "prov_derive" | "prov_set_fs" | "prov_set_clock_at"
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

/// 호출 지점의 실제 인자 보안 태그·클로저·동결 아일랜드·보유 락 스택을 반영해 클로저 본문을 재검증한다.
fn recheck_closure_call(
    sig: &ClosureSig,
    arg_infos: &[ExprInfo],
    call_span: Span,
    ctx: &VerifyCtx<'_>,
    frozen_islands: &mut HashSet<String>,
    held_locks: &mut Vec<i64>,
    diags: &mut Vec<Diagnostic>,
) -> SecurityTag {
    let mut call_vars = sig.captured_vars.clone();

    for (idx, pname) in sig.params.iter().enumerate() {
        let decl_sec = sig
            .param_types
            .get(idx)
            .and_then(|t| t.as_ref())
            .map(|t| t.security.clone())
            .unwrap_or(SecurityTag::Plain);
        let ainfo = arg_infos.get(idx);
        let arg_sec = ainfo
            .map(|a| a.security.clone())
            .unwrap_or(SecurityTag::Plain);
        if decl_sec == SecurityTag::Trusted && arg_sec == SecurityTag::Tainted {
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
        }
        let psec = merge_security(decl_sec, arg_sec);
        call_vars.insert(
            pname.clone(),
            VarInfo {
                mutable: false,
                security: psec,
                closure: ainfo.and_then(|a| a.closure.clone()),
                fn_refs: ainfo.map(|a| a.fn_refs.clone()).unwrap_or_default(),
                struct_type: ainfo.and_then(|a| a.struct_type.clone()),
                moved: false,
                ref_local: ainfo.and_then(|a| a.ref_local.clone()),
                is_float: ainfo.is_some_and(|a| a.is_float),
            },
        );
    }

    let rem = ctx.budget.get();
    if rem == 0 {
        return sig.return_sec.clone();
    }
    ctx.budget.set(rem.saturating_sub(1));

    let mut call_frozen = frozen_islands.clone();
    let mut call_locks = held_locks.clone();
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

    frozen_islands.extend(call_frozen);
    *held_locks = call_locks;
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

fn collect_pattern_verify<'a>(
    pat: &'a MatchPattern,
    sinfo: &ExprInfo,
    has_guard: bool,
    arm_vars: &mut HashMap<String, VarInfo>,
    has_wildcard: &mut bool,
    matched_enum: &mut Option<&'a str>,
    covered: &mut HashSet<&'a str>,
) {
    match pat {
        MatchPattern::Wildcard => {
            if !has_guard { *has_wildcard = true; }
        }
        MatchPattern::Int(_) | MatchPattern::Bool(_) | MatchPattern::Str(_) | MatchPattern::Range { .. } => {}
        MatchPattern::Or(alts) => {
            for a in alts {
                collect_pattern_verify(a, sinfo, has_guard, arm_vars, has_wildcard, matched_enum, covered);
            }
        }
        MatchPattern::Tuple(pats) => {
            for p in pats {
                let mut sub_wc = false;
                collect_pattern_verify(p, sinfo, has_guard, arm_vars, &mut sub_wc, matched_enum, covered);
            }
        }
        MatchPattern::EnumVariant { enum_name, variant, bindings } => {
            if let Some(en) = enum_name {
                *matched_enum = Some(en.as_str());
                if !has_guard { covered.insert(variant.as_str()); }
            } else if bindings.is_empty() && variant.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
                if !has_guard { *has_wildcard = true; }
                arm_vars.insert(
                    variant.clone(),
                    VarInfo {
                        mutable: false,
                        security: sinfo.security.clone(),
                        closure: None,
                        fn_refs: sinfo.fn_refs.clone(),
                        struct_type: None,
                        moved: false,
                        ref_local: None,
                        is_float: sinfo.is_float,
                    },
                );
            } else if !has_guard {
                covered.insert(variant.as_str());
            }
            for b in bindings {
                if b == "_" { continue; }
                arm_vars.insert(
                    b.clone(),
                    VarInfo {
                        mutable: false,
                        security: sinfo.security.clone(),
                        closure: None,
                        fn_refs: sinfo.fn_refs.clone(),
                        struct_type: None,
                        moved: false,
                        ref_local: None,
                        is_float: false,
                    },
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_match_common(
    subject: &Expr,
    arms: &[MatchArm],
    span: Span,
    ctx: &VerifyCtx<'_>,
    vars: &mut HashMap<String, VarInfo>,
    frozen_islands: &mut HashSet<String>,
    held_locks: &mut Vec<i64>,
    diags: &mut Vec<Diagnostic>,
    is_value_block: bool,
) -> Option<SecurityTag> {
    let sinfo = check_expr(subject, ctx, vars, frozen_islands, held_locks, diags);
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
    let mut ret_sec: Option<SecurityTag> = None;
    let mut has_wildcard = false;
    let mut matched_enum: Option<&str> = None;
    let mut covered: HashSet<&str> = HashSet::new();
    let mut merged_locks = held_locks.clone();
    let mut first_arm = true;

    for arm in arms {
        let mut arm_vars = vars.clone();
        collect_pattern_verify(
            &arm.pattern,
            &sinfo,
            arm.guard.is_some(),
            &mut arm_vars,
            &mut has_wildcard,
            &mut matched_enum,
            &mut covered,
        );
        let mut arm_frozen = frozen_islands.clone();
        let mut arm_locks = held_locks.clone();
        if let Some(g) = &arm.guard {
            let ginfo = check_expr(g, ctx, &mut arm_vars, &mut arm_frozen, &mut arm_locks, diags);
            if ginfo.security == SecurityTag::Secret {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: g.span().line,
                    col: g.span().col,
                    message: "`Secret<T>` 기밀 값이 `match` 가드 조건에 유입되었습니다.".to_string(),
                    fix: "비밀값 가드 분기 대신 상수-시간 비트 연산을 사용하세요.".to_string(),
                });
            }
        }
        if let Some(s) = check_stmts(&arm.body, ctx, &mut arm_vars, &mut arm_frozen, &mut arm_locks, diags, is_value_block) {
            combine_ret_sec(&mut ret_sec, s);
        }
        join_vars(vars, &arm_vars);
        frozen_islands.extend(arm_frozen);
        if first_arm {
            merged_locks = arm_locks;
            first_arm = false;
        } else {
            merged_locks = join_locks(&merged_locks, &arm_locks);
        }
    }
    *held_locks = merged_locks;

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
    ret_sec
}

fn check_expr(
    expr: &Expr,
    ctx: &VerifyCtx<'_>,
    vars: &mut HashMap<String, VarInfo>,
    frozen_islands: &mut HashSet<String>,
    held_locks: &mut Vec<i64>,
    diags: &mut Vec<Diagnostic>,
) -> ExprInfo {
    match expr {
        Expr::Int { .. } | Expr::Bool { .. } | Expr::Str { .. } => ExprInfo::plain(),
        Expr::Float { .. } => {
            let mut info = ExprInfo::plain();
            info.is_float = true;
            info
        }
        Expr::F128Lit { .. } => {
            let mut info = ExprInfo::plain();
            info.struct_type = Some(String::from("F128"));
            info.is_float = true;
            info
        }
        Expr::Ident { name, span } => {
            if let Some(v) = vars.get(name) {
                if v.moved {
                    diags.push(Diagnostic {
                        code: ERR_MOVED.to_string(),
                        id: "SN-OWN-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!(
                            "이미 소유권이 이동(move)되거나 해제(drop)된 변수 `{}`를 다시 사용할 수 없습니다.",
                            name
                        ),
                        fix: "이동 전에 값을 사용하거나 불변 빌림(`&`)을 전달하세요.".to_string(),
                    });
                }
                return ExprInfo {
                    security: v.security.clone(),
                    closure: v.closure.clone(),
                    fn_refs: v.fn_refs.clone(),
                    struct_type: v.struct_type.clone(),
                    ref_local: v.ref_local.clone(),
                    is_float: v.is_float,
                };
            }
            let mut info = ExprInfo::plain();
            if ctx.fn_effects.contains_key(name) || ctx.extern_set.contains(name.as_str()) {
                info.fn_refs.insert(name.clone());
            }
            info
        }
        Expr::Unary { operand, .. } => {
            let info = check_expr(operand, ctx, vars, frozen_islands, held_locks, diags);
            let mut out = ExprInfo::with_sec(info.security);
            out.is_float = info.is_float;
            out.struct_type = info.struct_type;
            out
        }
        Expr::Binary { op, left, right, span } => {
            let li = check_expr(left, ctx, vars, frozen_islands, held_locks, diags);
            let ri = check_expr(right, ctx, vars, frozen_islands, held_locks, diags);
            let ls = li.security;
            let rs = ri.security;
            let is_float = li.is_float || ri.is_float;
            if matches!(op, BinOp::And | BinOp::Or)
                && (ls == SecurityTag::Secret || rs == SecurityTag::Secret)
            {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: "`Secret<T>` 기밀 값이 단락 평가(`&&`/`||`) 분기 조건에 사용되어 타이밍 누설 위험이 있습니다.".to_string(),
                    fix: "단락 평가 대신 비트 연산(`bit_and`/`bit_or`) 상수-시간 마스크를 사용하세요.".to_string(),
                });
            }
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
                if !is_float && li.struct_type.is_none() {
                    if eval_const_int(right) == Some(0) {
                        diags.push(Diagnostic {
                            code: ERR_DIV0.to_string(),
                            id: "SN-DIV0-001".to_string(),
                            line: span.line,
                            col: span.col,
                            message: "컴파일 타임에 상수 0으로 나누는 연산이 감지되었습니다.".to_string(),
                            fix: "제수가 0이 아님을 보장하거나 `requires { count > 0 }` 계약을 추가하세요.".to_string(),
                        });
                    } else if ctx.func.is_never_panics {
                        let proved_nz = match right.as_ref() {
                            Expr::Int { value, .. } => *value != 0,
                            Expr::Ident { name, .. } => ctx.nonzero_vars.contains(name),
                            _ => eval_const_int(right).is_some_and(|v| v != 0),
                        };
                        if !proved_nz {
                            diags.push(Diagnostic {
                                code: ERR_NEVER_PANICS.to_string(),
                                id: "SN-TOTAL-001".to_string(),
                                line: span.line,
                                col: span.col,
                                message: format!(
                                    "`#[never_panics]` 함수 `{}`에서 0이 아님이 증명되지 않은 제수로 나눗셈/나머지를 수행했습니다.",
                                    ctx.func.name
                                ),
                                fix: "`requires { d != 0 }` 계약이나 `if d != 0 { ... }` 가드를 추가하세요.".to_string(),
                            });
                        }
                    }
                }
            }
            let mut out = ExprInfo::with_sec(merge_security(ls, rs));
            out.is_float = is_float && matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem);
            if matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem) {
                out.struct_type = li.struct_type.or(ri.struct_type);
            }
            out
        }
        Expr::Call { callee, args, span } => {
            let mut arg_infos = Vec::with_capacity(args.len());
            let mut arg_secs = Vec::with_capacity(args.len());
            for a in args {
                let ai = check_expr(a, ctx, vars, frozen_islands, held_locks, diags);
                arg_secs.push(ai.security.clone());
                arg_infos.push(ai);
            }

            // 계층 락(E89) 검증은 최상위/표현식 내부를 가리지 않고 항상 수행한다.
            check_leveled_lock_direct(callee, args, *span, held_locks, diags);

            // 0) 소유권 이동/해제 추적 (`move(x)` / `drop(x)`) -> 이후 사용 시 E48 차단
            if matches!(callee.as_str(), "move" | "drop") {
                if let Some(Expr::Ident { name, .. }) = args.first() {
                    if let Some(vi) = vars.get_mut(name) {
                        vi.moved = true;
                    }
                }
            }

            // 로컬 클로저/함수참조 변수 호출 처리
            if let Some(var_info) = vars.get(callee).cloned() {
                if let Some(sig) = &var_info.closure {
                    let ret_sec = if ctx.recheck_depth < MAX_VERIFY_CLOSURE_RECHECK_DEPTH {
                        recheck_closure_call(sig, &arg_infos, *span, ctx, frozen_islands, held_locks, diags)
                    } else {
                        sig.return_sec.clone()
                    };
                    return ExprInfo::with_sec(ret_sec);
                }
                if !var_info.fn_refs.is_empty() {
                    let mut out_sec = SecurityTag::Plain;
                    for target in &var_info.fn_refs {
                        let s = check_callee_policies(target, &arg_secs, *span, ctx, diags);
                        out_sec = merge_security(out_sec, s);
                    }
                    return ExprInfo::with_sec(out_sec);
                }
            }

            // 1) 메모리 기본 포인터(arg0) 및 인덱스(arg1) Secret 타이밍 누설 차단 (E88)
            if (callee.starts_with("mem_get_") || callee.starts_with("mem_set_"))
                && (arg_secs.first() == Some(&SecurityTag::Secret)
                    || arg_secs.get(1) == Some(&SecurityTag::Secret))
            {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: format!(
                        "`Secret<T>` 기밀 값이 메모리 주소/오프셋 인자로 `{}(...)`에 전달되어 캐시 타이밍 누설 위험이 있습니다.",
                        callee
                    ),
                    fix: "비밀값 기반 메모리 주소·오프셋 대신 고정 스캔 + 비트마스크 선택을 사용하세요.".to_string(),
                });
            }

            // 2) Secret<T> 출력/문자열보간 유출 차단 (E82)
            if matches!(
                callee.as_str(),
                "print_i64" | "print_i32" | "print_f64" | "print_str" | "println" | "sys_write_buf" | "__sn_fmt_val"
            ) && arg_secs.contains(&SecurityTag::Secret)
            {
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

            // 3) Tainted<T> 싱크 차단 (E81)
            if matches!(callee.as_str(), "dll_open" | "dll_sym" | "mem_alloc" | "__sn_fmt_val")
                && arg_secs.contains(&SecurityTag::Tainted)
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

            // 4) OWN-ISLAND freeze() 이후 가변 할당 차단 (E91)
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

            // 5) 이펙트 / #[total] / #[never_panics] / 파라미터·반환 보안 태그 정책
            let ret_sec = check_callee_policies(callee, &arg_secs, *span, ctx, diags);

            // 6) `fn_addr(f)` 함수 참조 보존
            if callee == "fn_addr" {
                let mut info = ExprInfo::with_sec(ret_sec);
                if let Some(a0) = arg_infos.first() {
                    info.fn_refs = a0.fn_refs.clone();
                    info.closure = a0.closure.clone();
                }
                return info;
            }

            // 7) `dll_call*` 간접 콜백 경유 클로저/함수참조 재검증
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
                if let Some(target_info) = arg_infos.first() {
                    let rest_infos = &arg_infos[1..];
                    let rest_secs = &arg_secs[1..];
                    if let Some(sig) = &target_info.closure {
                        let rsec = if ctx.recheck_depth < MAX_VERIFY_CLOSURE_RECHECK_DEPTH {
                            recheck_closure_call(sig, rest_infos, *span, ctx, frozen_islands, held_locks, diags)
                        } else {
                            sig.return_sec.clone()
                        };
                        return ExprInfo::with_sec(rsec);
                    }
                    if !target_info.fn_refs.is_empty() {
                        let mut out_sec = SecurityTag::Plain;
                        for fname in &target_info.fn_refs {
                            let s = check_callee_policies(fname, rest_secs, *span, ctx, diags);
                            out_sec = merge_security(out_sec, s);
                        }
                        return ExprInfo::with_sec(out_sec);
                    }
                }
            }

            let mut out = ExprInfo::with_sec(ret_sec);
            if callee.starts_with("f64_") && !matches!(callee.as_str(), "f64_to_i64" | "f64_to_bits" | "f64_eq" | "f64_lt" | "f64_le" | "f64_gt" | "f64_ge" | "f64_is_nan" | "f64_is_inf" | "f64_is_finite") {
                out.is_float = true;
            }
            if callee.starts_with("f128_") && !matches!(callee.as_str(), "f128_to_str" | "f128_cmp") {
                out.is_float = true;
                if callee != "f128_to_f64" {
                    out.struct_type = Some(String::from("F128"));
                }
            }
            out
        }
        Expr::CallExpr { callee, args, span } => {
            // `obj.method(args)` impl 메서드 호출 정적 검증
            if let Expr::Field { obj, field, .. } = callee.as_ref() {
                let obj_info = check_expr(obj, ctx, vars, frozen_islands, held_locks, diags);
                let mut arg_secs = vec![obj_info.security.clone()];
                for a in args {
                    arg_secs.push(check_expr(a, ctx, vars, frozen_islands, held_locks, diags).security);
                }
                if let Some(st) = &obj_info.struct_type {
                    let mname = format!("{}::{}", st, field);
                    if ctx.fn_effects.contains_key(&mname) {
                        let rsec = check_callee_policies(&mname, &arg_secs, *span, ctx, diags);
                        return ExprInfo::with_sec(rsec);
                    }
                }
                return ExprInfo::with_sec(obj_info.security);
            }

            let callee_info = check_expr(callee, ctx, vars, frozen_islands, held_locks, diags);
            let mut arg_infos = Vec::with_capacity(args.len());
            let mut arg_secs = Vec::with_capacity(args.len());
            for a in args {
                let ai = check_expr(a, ctx, vars, frozen_islands, held_locks, diags);
                arg_secs.push(ai.security.clone());
                arg_infos.push(ai);
            }

            let mut out_sec = callee_info.security;
            if let Some(sig) = callee_info.closure {
                let rsec = if ctx.recheck_depth < MAX_VERIFY_CLOSURE_RECHECK_DEPTH {
                    recheck_closure_call(&sig, &arg_infos, *span, ctx, frozen_islands, held_locks, diags)
                } else {
                    sig.return_sec
                };
                out_sec = merge_security(out_sec, rsec);
            }
            for fname in &callee_info.fn_refs {
                let s = check_callee_policies(fname, &arg_secs, *span, ctx, diags);
                out_sec = merge_security(out_sec, s);
            }
            ExprInfo::with_sec(out_sec)
        }
        Expr::Field { obj, .. } => {
            let info = check_expr(obj, ctx, vars, frozen_islands, held_locks, diags);
            ExprInfo {
                security: info.security,
                closure: None,
                fn_refs: info.fn_refs,
                struct_type: None,
                ref_local: None,
                is_float: false,
            }
        }
        Expr::Index { obj, index, span } => {
            let info = check_expr(obj, ctx, vars, frozen_islands, held_locks, diags);
            let idx_info = check_expr(index, ctx, vars, frozen_islands, held_locks, diags);
            if info.security == SecurityTag::Secret || idx_info.security == SecurityTag::Secret {
                diags.push(Diagnostic {
                    code: ERR_CONSTANT_TIME.to_string(),
                    id: "SN-CT-001".to_string(),
                    line: span.line,
                    col: span.col,
                    message: "`Secret<T>` 기밀 값을 배열 기본 포인터 또는 인덱스로 사용할 수 없습니다 (캐시 타이밍 부채널 차단).".to_string(),
                    fix: "비밀값 인덱싱 대신 상수-시간 비트 마스크 선택을 사용하세요.".to_string(),
                });
            }
            ExprInfo {
                security: info.security,
                closure: info.closure,
                fn_refs: info.fn_refs,
                struct_type: None,
                ref_local: None,
                is_float: false,
            }
        }
        Expr::Slice { obj, start, end, span, .. } => {
            let info = check_expr(obj, ctx, vars, frozen_islands, held_locks, diags);
            let mut sec = info.security;
            if let Some(s) = start {
                let si = check_expr(s, ctx, vars, frozen_islands, held_locks, diags);
                if si.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값을 슬라이스 인덱스로 사용할 수 없습니다.".to_string(),
                        fix: "고정 경계 슬라이스를 사용하세요.".to_string(),
                    });
                }
                sec = merge_security(sec, si.security);
            }
            if let Some(e) = end {
                let ei = check_expr(e, ctx, vars, frozen_islands, held_locks, diags);
                if ei.security == SecurityTag::Secret {
                    diags.push(Diagnostic {
                        code: ERR_CONSTANT_TIME.to_string(),
                        id: "SN-CT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: "`Secret<T>` 기밀 값을 슬라이스 경계로 사용할 수 없습니다.".to_string(),
                        fix: "고정 경계 슬라이스를 사용하세요.".to_string(),
                    });
                }
                sec = merge_security(sec, ei.security);
            }
            ExprInfo::with_sec(sec)
        }
        Expr::ArrayLit { items, .. } | Expr::TupleLit { items, .. } => {
            let mut agg = SecurityTag::Plain;
            let mut fn_refs = HashSet::new();
            let mut first_closure = None;
            for item in items {
                let ii = check_expr(item, ctx, vars, frozen_islands, held_locks, diags);
                if ii.security == SecurityTag::Secret || ii.security == SecurityTag::Tainted {
                    agg = merge_security(agg, ii.security);
                }
                fn_refs.extend(ii.fn_refs);
                if first_closure.is_none() {
                    first_closure = ii.closure;
                }
            }
            ExprInfo {
                security: agg,
                closure: first_closure,
                fn_refs,
                struct_type: None,
                ref_local: None,
                is_float: false,
            }
        }
        Expr::StructLit { name, fields, .. } => {
            let mut agg = SecurityTag::Plain;
            let mut fn_refs = HashSet::new();
            for (_, v) in fields {
                let vi = check_expr(v, ctx, vars, frozen_islands, held_locks, diags);
                if vi.security == SecurityTag::Secret || vi.security == SecurityTag::Tainted {
                    agg = merge_security(agg, vi.security);
                }
                fn_refs.extend(vi.fn_refs);
            }
            ExprInfo {
                security: agg,
                closure: None,
                fn_refs,
                struct_type: Some(name.clone()),
                ref_local: None,
                is_float: name == "F128",
            }
        }
        Expr::EnumLit { enum_name, variant, args, span } => {
            let mut agg = SecurityTag::Plain;
            let mut fn_refs = HashSet::new();
            let mut arg_secs = Vec::with_capacity(args.len());
            for a in args {
                let ai = check_expr(a, ctx, vars, frozen_islands, held_locks, diags);
                arg_secs.push(ai.security.clone());
                if ai.security == SecurityTag::Secret || ai.security == SecurityTag::Tainted {
                    agg = merge_security(agg, ai.security);
                }
                fn_refs.extend(ai.fn_refs);
            }
            let assoc = format!("{}::{}", enum_name, variant);
            if ctx.fn_effects.contains_key(&assoc) {
                let rsec = check_callee_policies(&assoc, &arg_secs, *span, ctx, diags);
                agg = merge_security(agg, rsec);
            }
            ExprInfo {
                security: agg,
                closure: None,
                fn_refs,
                struct_type: if enum_name == "F128" || ctx.fn_effects.contains_key(&assoc) {
                    Some(enum_name.clone())
                } else {
                    None
                },
                ref_local: None,
                is_float: enum_name == "F128",
            }
        }
        Expr::IfExpr { cond, then_branch, else_branch, span } => {
            let cinfo = check_expr(cond, ctx, vars, frozen_islands, held_locks, diags);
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
            let mut then_nz = ctx.nonzero_vars.clone();
            collect_nonzero_from_expr(cond, &mut then_nz);
            let then_ctx = VerifyCtx { nonzero_vars: &then_nz, ..*ctx };
            let mut tv = vars.clone();
            let mut tf = frozen_islands.clone();
            let mut tl = held_locks.clone();
            let ts = check_stmts(then_branch, &then_ctx, &mut tv, &mut tf, &mut tl, diags, true)
                .unwrap_or(SecurityTag::Plain);
            let mut ev = vars.clone();
            let mut ef = frozen_islands.clone();
            let mut el = held_locks.clone();
            let es = check_stmts(else_branch, ctx, &mut ev, &mut ef, &mut el, diags, true)
                .unwrap_or(SecurityTag::Plain);
            join_vars(vars, &tv);
            join_vars(vars, &ev);
            frozen_islands.extend(tf);
            frozen_islands.extend(ef);
            *held_locks = join_locks(&tl, &el);
            ExprInfo::with_sec(merge_security(ts, es))
        }
        Expr::MatchExpr { subject, arms, span } => {
            let sec = check_match_common(subject, arms, *span, ctx, vars, frozen_islands, held_locks, diags, true)
                .unwrap_or(SecurityTag::Plain);
            ExprInfo::with_sec(sec)
        }
        Expr::Closure { params, param_types, body, .. } => {
            let mut closure_vars = vars.clone();
            for (idx, pname) in params.iter().enumerate() {
                let pty = param_types.get(idx).and_then(|t| t.as_ref());
                let psec = pty.map(|t| t.security.clone()).unwrap_or(SecurityTag::Plain);
                let is_float = pty.is_some_and(|t| t.name == "f64" || t.name == "f32");
                closure_vars.insert(
                    pname.clone(),
                    VarInfo {
                        mutable: false,
                        security: psec,
                        closure: None,
                        fn_refs: HashSet::new(),
                        struct_type: None,
                        moved: false,
                        ref_local: None,
                        is_float,
                    },
                );
            }
            let mut closure_frozen = frozen_islands.clone();
            let mut closure_locks = held_locks.clone();
            let return_sec = check_stmts(
                body,
                ctx,
                &mut closure_vars,
                &mut closure_frozen,
                &mut closure_locks,
                diags,
                true,
            )
            .unwrap_or(SecurityTag::Plain);

            ExprInfo {
                security: SecurityTag::Plain,
                closure: Some(Box::new(ClosureSig {
                    params: params.clone(),
                    param_types: param_types.clone(),
                    body: body.clone(),
                    captured_vars: vars.clone(),
                    return_sec,
                })),
                fn_refs: HashSet::new(),
                struct_type: None,
                ref_local: None,
                is_float: false,
            }
        }
        Expr::AddrOf { name, mutable, span } => {
            let mut sec = SecurityTag::Plain;
            let is_local = vars.contains_key(name);
            if let Some(v) = vars.get(name) {
                if v.moved {
                    diags.push(Diagnostic {
                        code: ERR_MOVED.to_string(),
                        id: "SN-OWN-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!("이미 이동된 변수 `{}`의 참조를 빌릴 수 없습니다.", name),
                        fix: "이동 전에 참조를 빌리세요.".to_string(),
                    });
                }
                if *mutable && !v.mutable {
                    diags.push(Diagnostic {
                        code: ERR_MUT.to_string(),
                        id: "SN-MUT-001".to_string(),
                        line: span.line,
                        col: span.col,
                        message: format!("불변 변수 `{}`에서 가변 참조 `&mut {}`를 생성할 수 없습니다.", name, name),
                        fix: format!("`let mut {} = ...;`로 가변 선언하세요.", name),
                    });
                }
                sec = v.security.clone();
            }
            let mut info = ExprInfo::with_sec(sec);
            let is_param = ctx.func.params.iter().any(|p| &p.name == name);
            if is_local && !is_param {
                info.ref_local = Some(name.clone());
            }
            info
        }
        Expr::Deref { operand, .. } => {
            let info = check_expr(operand, ctx, vars, frozen_islands, held_locks, diags);
            ExprInfo::with_sec(info.security)
        }
        Expr::Perform { args, .. } => {
            let mut agg = SecurityTag::Plain;
            for a in args {
                let ai = check_expr(a, ctx, vars, frozen_islands, held_locks, diags);
                agg = merge_security(agg, ai.security);
            }
            ExprInfo::with_sec(agg)
        }
        Expr::Handle { body, arms, .. } => {
            let mut hvars = vars.clone();
            let mut hfrozen = frozen_islands.clone();
            let mut hlocks = held_locks.clone();
            let mut agg = check_stmts(body, ctx, &mut hvars, &mut hfrozen, &mut hlocks, diags, true)
                .unwrap_or(SecurityTag::Plain);
            join_vars(vars, &hvars);
            frozen_islands.extend(hfrozen);
            for arm in arms {
                let mut avars = vars.clone();
                for an in &arm.arg_names {
                    avars.insert(
                        an.clone(),
                        VarInfo {
                            mutable: false,
                            security: SecurityTag::Plain,
                            closure: None,
                            fn_refs: HashSet::new(),
                            struct_type: None,
                            moved: false,
                            ref_local: None,
                            is_float: false,
                        },
                    );
                }
                avars.insert(
                    arm.cont_name.clone(),
                    VarInfo {
                        mutable: false,
                        security: SecurityTag::Plain,
                        closure: None,
                        fn_refs: HashSet::new(),
                        struct_type: None,
                        moved: false,
                        ref_local: None,
                        is_float: false,
                    },
                );
                let mut afrozen = frozen_islands.clone();
                let mut alocks = held_locks.clone();
                if let Some(s) = check_stmts(&arm.body, ctx, &mut avars, &mut afrozen, &mut alocks, diags, true) {
                    agg = merge_security(agg, s);
                }
                join_vars(vars, &avars);
                frozen_islands.extend(afrozen);
            }
            ExprInfo::with_sec(agg)
        }
    }
}
