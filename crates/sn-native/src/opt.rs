//! Synapse Lang MIR 최적화 패스 (`sn-native/src/opt.rs`, 외부 크레이트 0개)
//! - 소형 순수 함수 인라이닝, 상수 폴딩, 대수 단순화, 강도 축소(`* 2^k`, 음이 아닌 `/ 2^k`, `% 2^k`),
//!   데드 브랜치/데드 코드 제거, 계약 기반 최적화(CGO: `abs`/`clamp`/0 나눗셈 가드 소거)

use std::collections::{HashMap, HashSet};

use sn_mir::{EffectKind, MirBinOp, MirExpr, MirFunction, MirModule, MirStmt, MirUnaryOp};

/// 변수 구간 하한/상한 (`[lo, hi]`) 및 기호 상한(예: `i <= n`)
#[derive(Debug, Clone, Default)]
pub struct BoundsInfo {
    pub num: HashMap<String, (i128, i128)>,
    pub sym_upper: HashMap<String, String>,
}

impl BoundsInfo {
    fn get_num(&self, name: &str) -> (i128, i128) {
        self.num
            .get(name)
            .copied()
            .unwrap_or((i128::MIN / 4, i128::MAX / 4))
    }

    fn set_lo(&mut self, name: &str, lo: i128) {
        let cur = self.get_num(name);
        self.num.insert(name.to_string(), (cur.0.max(lo), cur.1));
    }

    fn set_hi(&mut self, name: &str, hi: i128) {
        let cur = self.get_num(name);
        self.num.insert(name.to_string(), (cur.0, cur.1.min(hi)));
    }

    fn is_non_neg(&self, expr: &MirExpr) -> bool {
        match expr {
            MirExpr::Int(v) => *v >= 0,
            MirExpr::Var(n) => self.get_num(n).0 >= 0,
            _ => false,
        }
    }

    fn is_non_zero_var(&self, name: &str) -> bool {
        let (lo, hi) = self.get_num(name);
        lo > 0 || hi < 0
    }

    fn expr_in_range(&self, expr: &MirExpr, lo_expr: &MirExpr, hi_expr: &MirExpr) -> bool {
        let lo_ok = match (expr, lo_expr) {
            (MirExpr::Var(v), MirExpr::Int(lo)) => self.get_num(v).0 >= *lo as i128,
            (MirExpr::Int(v), MirExpr::Int(lo)) => *v >= *lo,
            _ => false,
        };
        if !lo_ok {
            return false;
        }
        match (expr, hi_expr) {
            (MirExpr::Var(v), MirExpr::Int(hi)) => self.get_num(v).1 <= *hi as i128,
            (MirExpr::Int(v), MirExpr::Int(hi)) => *v <= *hi,
            (MirExpr::Var(v), MirExpr::Var(hi_v)) => {
                self.sym_upper.get(v).map(String::as_str) == Some(hi_v.as_str())
            }
            _ => false,
        }
    }
}

/// 최적화된 단일 함수와 CGO 메타데이터
#[derive(Debug, Clone)]
pub struct OptFunc {
    pub func: MirFunction,
    pub non_zero_vars: HashSet<String>,
}

/// 최적화된 모듈
#[derive(Debug, Clone)]
pub struct OptModule {
    pub name: String,
    pub funcs: Vec<OptFunc>,
}

/// 소형 순수 단일 반환 함수 인라이닝 후보
struct InlineCand {
    params: Vec<String>,
    expr: MirExpr,
}

fn expr_calls_name(e: &MirExpr, name: &str) -> bool {
    match e {
        MirExpr::Call(callee, args) => {
            callee == name || args.iter().any(|a| expr_calls_name(a, name))
        }
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            expr_calls_name(inner, name)
        }
        MirExpr::Binary(_, l, r) => expr_calls_name(l, name) || expr_calls_name(r, name),
        _ => false,
    }
}

fn is_trivial_arg(e: &MirExpr) -> bool {
    matches!(e, MirExpr::Var(_) | MirExpr::Int(_) | MirExpr::Bool(_))
}

fn subst_expr(e: &MirExpr, map: &HashMap<String, MirExpr>) -> MirExpr {
    match e {
        MirExpr::Var(n) => map.get(n).cloned().unwrap_or_else(|| e.clone()),
        MirExpr::Unary(op, inner) => MirExpr::Unary(*op, Box::new(subst_expr(inner, map))),
        MirExpr::Binary(op, l, r) => {
            MirExpr::Binary(*op, Box::new(subst_expr(l, map)), Box::new(subst_expr(r, map)))
        }
        MirExpr::Call(callee, args) => {
            MirExpr::Call(callee.clone(), args.iter().map(|a| subst_expr(a, map)).collect())
        }
        MirExpr::OkVal(inner) => MirExpr::OkVal(Box::new(subst_expr(inner, map))),
        MirExpr::Try(inner) => MirExpr::Try(Box::new(subst_expr(inner, map))),
        other => other.clone(),
    }
}

fn inline_in_expr(e: MirExpr, cands: &HashMap<String, InlineCand>) -> MirExpr {
    match e {
        MirExpr::Unary(op, inner) => MirExpr::Unary(op, Box::new(inline_in_expr(*inner, cands))),
        MirExpr::Binary(op, l, r) => MirExpr::Binary(
            op,
            Box::new(inline_in_expr(*l, cands)),
            Box::new(inline_in_expr(*r, cands)),
        ),
        MirExpr::OkVal(inner) => MirExpr::OkVal(Box::new(inline_in_expr(*inner, cands))),
        MirExpr::Try(inner) => MirExpr::Try(Box::new(inline_in_expr(*inner, cands))),
        MirExpr::Call(callee, args) => {
            let new_args: Vec<MirExpr> = args.into_iter().map(|a| inline_in_expr(a, cands)).collect();
            if let Some(cand) = cands.get(&callee) {
                if cand.params.len() == new_args.len() && new_args.iter().all(is_trivial_arg) {
                    let mut map = HashMap::new();
                    for (p, a) in cand.params.iter().zip(new_args.iter()) {
                        map.insert(p.clone(), a.clone());
                    }
                    return subst_expr(&cand.expr, &map);
                }
            }
            MirExpr::Call(callee, new_args)
        }
        other => other,
    }
}

fn inline_in_stmts(stmts: Vec<MirStmt>, cands: &HashMap<String, InlineCand>) -> Vec<MirStmt> {
    stmts
        .into_iter()
        .map(|st| match st {
            MirStmt::Let {
                name,
                mutable,
                ty,
                value,
            } => MirStmt::Let {
                name,
                mutable,
                ty,
                value: inline_in_expr(value, cands),
            },
            MirStmt::Assign { name, value } => MirStmt::Assign {
                name,
                value: inline_in_expr(value, cands),
            },
            MirStmt::ExprStmt(e) => MirStmt::ExprStmt(inline_in_expr(e, cands)),
            MirStmt::Return(Some(e)) => MirStmt::Return(Some(inline_in_expr(e, cands))),
            MirStmt::Return(None) => MirStmt::Return(None),
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => MirStmt::If {
                cond: inline_in_expr(cond, cands),
                then_body: inline_in_stmts(then_body, cands),
                else_body: inline_in_stmts(else_body, cands),
            },
            MirStmt::While {
                cond,
                invariant,
                body,
            } => MirStmt::While {
                cond: inline_in_expr(cond, cands),
                invariant,
                body: inline_in_stmts(body, cands),
            },
            MirStmt::Prove(e) => MirStmt::Prove(inline_in_expr(e, cands)),
            MirStmt::Decreases(e) => MirStmt::Decreases(inline_in_expr(e, cands)),
            MirStmt::UnsafeBlock(body) => MirStmt::UnsafeBlock(inline_in_stmts(body, cands)),
            MirStmt::Break => MirStmt::Break,
            MirStmt::Continue => MirStmt::Continue,
        })
        .collect()
}

fn extract_bounds_from_expr(e: &MirExpr, out: &mut BoundsInfo) {
    match e {
        MirExpr::Binary(MirBinOp::And, l, r) => {
            extract_bounds_from_expr(l, out);
            extract_bounds_from_expr(r, out);
        }
        MirExpr::Binary(op, l, r) => match (l.as_ref(), r.as_ref(), op) {
            (MirExpr::Var(v), MirExpr::Int(c), MirBinOp::Ge) => out.set_lo(v, *c as i128),
            (MirExpr::Var(v), MirExpr::Int(c), MirBinOp::Gt) => out.set_lo(v, *c as i128 + 1),
            (MirExpr::Var(v), MirExpr::Int(c), MirBinOp::Le) => out.set_hi(v, *c as i128),
            (MirExpr::Var(v), MirExpr::Int(c), MirBinOp::Lt) => out.set_hi(v, *c as i128 - 1),
            (MirExpr::Var(v), MirExpr::Int(c), MirBinOp::Eq) => {
                out.set_lo(v, *c as i128);
                out.set_hi(v, *c as i128);
            }
            (MirExpr::Int(c), MirExpr::Var(v), MirBinOp::Le) => out.set_lo(v, *c as i128),
            (MirExpr::Int(c), MirExpr::Var(v), MirBinOp::Lt) => out.set_lo(v, *c as i128 + 1),
            (MirExpr::Int(c), MirExpr::Var(v), MirBinOp::Ge) => out.set_hi(v, *c as i128),
            (MirExpr::Int(c), MirExpr::Var(v), MirBinOp::Gt) => out.set_hi(v, *c as i128 - 1),
            (MirExpr::Var(v), MirExpr::Var(u), MirBinOp::Le | MirBinOp::Lt) => {
                out.sym_upper.insert(v.clone(), u.clone());
            }
            _ => {}
        },
        _ => {}
    }
}

fn pow2_shift(v: i64) -> Option<i64> {
    if v > 1 && (v & (v - 1)) == 0 {
        Some(v.trailing_zeros() as i64)
    } else {
        None
    }
}

fn simplify_expr(e: MirExpr, bounds: &BoundsInfo) -> MirExpr {
    match e {
        MirExpr::Unary(op, inner) => {
            let s = simplify_expr(*inner, bounds);
            match (op, &s) {
                (MirUnaryOp::Neg, MirExpr::Int(v)) => MirExpr::Int(v.wrapping_neg()),
                (MirUnaryOp::Neg, MirExpr::Float(bits)) => {
                    MirExpr::Float((-f64::from_bits(*bits)).to_bits())
                }
                (MirUnaryOp::Not, MirExpr::Bool(b)) => MirExpr::Bool(!b),
                _ => MirExpr::Unary(op, Box::new(s)),
            }
        }
        MirExpr::OkVal(inner) => MirExpr::OkVal(Box::new(simplify_expr(*inner, bounds))),
        MirExpr::Try(inner) => MirExpr::Try(Box::new(simplify_expr(*inner, bounds))),
        MirExpr::Call(name, args) => {
            let sa: Vec<MirExpr> = args.into_iter().map(|a| simplify_expr(a, bounds)).collect();
            // CGO 1: abs(x) where x >= 0 -> x
            if name == "abs" && sa.len() == 1 && bounds.is_non_neg(&sa[0]) {
                return sa.into_iter().next().unwrap();
            }
            // CGO 2: clamp(x, lo, hi) where lo <= x <= hi -> x
            if name == "clamp" && sa.len() == 3 && bounds.expr_in_range(&sa[0], &sa[1], &sa[2]) {
                return sa.into_iter().next().unwrap();
            }
            // 상수 폴딩: abs/min/max/clamp
            if name == "abs" && sa.len() == 1 {
                if let MirExpr::Int(v) = sa[0] {
                    return MirExpr::Int(v.abs());
                }
            }
            if name == "min" && sa.len() == 2 {
                if let (MirExpr::Int(a), MirExpr::Int(b)) = (&sa[0], &sa[1]) {
                    return MirExpr::Int((*a).min(*b));
                }
            }
            if name == "max" && sa.len() == 2 {
                if let (MirExpr::Int(a), MirExpr::Int(b)) = (&sa[0], &sa[1]) {
                    return MirExpr::Int((*a).max(*b));
                }
            }
            if name == "clamp" && sa.len() == 3 {
                if let (MirExpr::Int(v), MirExpr::Int(lo), MirExpr::Int(hi)) = (&sa[0], &sa[1], &sa[2]) {
                    return MirExpr::Int((*v).max(*lo).min(*hi));
                }
            }
            MirExpr::Call(name, sa)
        }
        MirExpr::Binary(op, l, r) => {
            let sl = simplify_expr(*l, bounds);
            let sr = simplify_expr(*r, bounds);

            // 상수 폴딩
            if let (MirExpr::Int(a), MirExpr::Int(b)) = (&sl, &sr) {
                let folded = match op {
                    MirBinOp::Add => Some(MirExpr::Int(a.wrapping_add(*b))),
                    MirBinOp::Sub => Some(MirExpr::Int(a.wrapping_sub(*b))),
                    MirBinOp::Mul => Some(MirExpr::Int(a.wrapping_mul(*b))),
                    MirBinOp::Div => Some(MirExpr::Int(if *b == 0 { 0 } else { a.wrapping_div(*b) })),
                    MirBinOp::Rem => Some(MirExpr::Int(if *b == 0 { 0 } else { a.wrapping_rem(*b) })),
                    MirBinOp::Eq => Some(MirExpr::Bool(a == b)),
                    MirBinOp::Ne => Some(MirExpr::Bool(a != b)),
                    MirBinOp::Lt => Some(MirExpr::Bool(a < b)),
                    MirBinOp::Le => Some(MirExpr::Bool(a <= b)),
                    MirBinOp::Gt => Some(MirExpr::Bool(a > b)),
                    MirBinOp::Ge => Some(MirExpr::Bool(a >= b)),
                    _ => None,
                };
                if let Some(f) = folded {
                    return f;
                }
            }
            if let (MirExpr::Float(ab), MirExpr::Float(bb)) = (&sl, &sr) {
                let a = f64::from_bits(*ab);
                let b = f64::from_bits(*bb);
                let folded = match op {
                    MirBinOp::FAdd => Some(MirExpr::Float((a + b).to_bits())),
                    MirBinOp::FSub => Some(MirExpr::Float((a - b).to_bits())),
                    MirBinOp::FMul => Some(MirExpr::Float((a * b).to_bits())),
                    MirBinOp::FDiv => Some(MirExpr::Float((a / b).to_bits())),
                    _ => None,
                };
                if let Some(f) = folded {
                    return f;
                }
            }
            if let (MirExpr::Bool(a), MirExpr::Bool(b)) = (&sl, &sr) {
                match op {
                    MirBinOp::And => return MirExpr::Bool(*a && *b),
                    MirBinOp::Or => return MirExpr::Bool(*a || *b),
                    _ => {}
                }
            }

            // 대수 항등식 & 강도 축소
            match (op, &sl, &sr) {
                (MirBinOp::Add, _, MirExpr::Int(0)) => return sl,
                (MirBinOp::Add, MirExpr::Int(0), _) => return sr,
                (MirBinOp::Sub, _, MirExpr::Int(0)) => return sl,
                (MirBinOp::Mul, _, MirExpr::Int(1)) => return sl,
                (MirBinOp::Mul, MirExpr::Int(1), _) => return sr,
                (MirBinOp::Mul, _, MirExpr::Int(0)) | (MirBinOp::Mul, MirExpr::Int(0), _) => {
                    return MirExpr::Int(0);
                }
                (MirBinOp::Div, _, MirExpr::Int(1)) => return sl,
                (MirBinOp::Mul, _, MirExpr::Int(k)) => {
                    if let Some(sh) = pow2_shift(*k) {
                        return MirExpr::Call("shl".to_string(), vec![sl, MirExpr::Int(sh)]);
                    }
                }
                // CGO 3: 음이 아닌 변수의 2의 거듭제곱 나눗셈/나머지 -> shr / bit_and
                (MirBinOp::Div, _, MirExpr::Int(k)) if bounds.is_non_neg(&sl) => {
                    if let Some(sh) = pow2_shift(*k) {
                        return MirExpr::Call("shr".to_string(), vec![sl, MirExpr::Int(sh)]);
                    }
                }
                (MirBinOp::Rem, _, MirExpr::Int(k))
                    if bounds.is_non_neg(&sl) && pow2_shift(*k).is_some() =>
                {
                    return MirExpr::Call(
                        "bit_and".to_string(),
                        vec![sl, MirExpr::Int(*k - 1)],
                    );
                }
                _ => {}
            }

            MirExpr::Binary(op, Box::new(sl), Box::new(sr))
        }
        other => other,
    }
}

fn stmt_monotonically_inc(stmts: &[MirStmt], var: &str) -> bool {
    let mut updated = false;
    for st in stmts {
        match st {
            MirStmt::Assign { name, value } if name == var => {
                if let MirExpr::Binary(MirBinOp::Add, l, r) = value {
                    if matches!(l.as_ref(), MirExpr::Var(v) if v == var)
                        && matches!(r.as_ref(), MirExpr::Int(k) if *k > 0)
                    {
                        updated = true;
                        continue;
                    }
                }
                return false;
            }
            MirStmt::If {
                then_body,
                else_body,
                ..
            } => {
                if !stmt_monotonically_inc(then_body, var)
                    && then_body
                        .iter()
                        .any(|s| matches!(s, MirStmt::Assign { name, .. } if name == var))
                {
                    return false;
                }
                if !stmt_monotonically_inc(else_body, var)
                    && else_body
                        .iter()
                        .any(|s| matches!(s, MirStmt::Assign { name, .. } if name == var))
                {
                    return false;
                }
            }
            MirStmt::While { body, .. }
                if !stmt_monotonically_inc(body, var)
                    && body
                        .iter()
                        .any(|s| matches!(s, MirStmt::Assign { name, .. } if name == var)) =>
            {
                return false;
            }
            _ => {}
        }
    }
    updated
}

fn simplify_stmts(stmts: Vec<MirStmt>, base_bounds: &BoundsInfo) -> Vec<MirStmt> {
    let mut out = Vec::new();
    let cur_bounds = base_bounds.clone();
    let mut init_non_neg: HashSet<String> = HashSet::new();
    for (k, (lo, _)) in &base_bounds.num {
        if *lo >= 0 {
            init_non_neg.insert(k.clone());
        }
    }

    for st in stmts {
        match st {
            MirStmt::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                let sv = simplify_expr(value, &cur_bounds);
                if matches!(sv, MirExpr::Int(v) if v >= 0) {
                    init_non_neg.insert(name.clone());
                } else if !mutable {
                    init_non_neg.remove(&name);
                }
                out.push(MirStmt::Let {
                    name,
                    mutable,
                    ty,
                    value: sv,
                });
            }
            MirStmt::Assign { name, value } => {
                let sv = simplify_expr(value, &cur_bounds);
                out.push(MirStmt::Assign { name, value: sv });
            }
            MirStmt::ExprStmt(e) => {
                out.push(MirStmt::ExprStmt(simplify_expr(e, &cur_bounds)));
            }
            MirStmt::Return(v) => {
                out.push(MirStmt::Return(v.map(|e| simplify_expr(e, &cur_bounds))));
                break; // Return 이후 데드 코드 제거
            }
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let sc = simplify_expr(cond, &cur_bounds);
                match sc {
                    MirExpr::Bool(true) => {
                        out.extend(simplify_stmts(then_body, &cur_bounds));
                    }
                    MirExpr::Bool(false) => {
                        out.extend(simplify_stmts(else_body, &cur_bounds));
                    }
                    other => {
                        let mut t_bounds = cur_bounds.clone();
                        extract_bounds_from_expr(&other, &mut t_bounds);
                        out.push(MirStmt::If {
                            cond: other,
                            then_body: simplify_stmts(then_body, &t_bounds),
                            else_body: simplify_stmts(else_body, &cur_bounds),
                        });
                    }
                }
            }
            MirStmt::While {
                cond,
                invariant,
                body,
            } => {
                let sc = simplify_expr(cond, &cur_bounds);
                if matches!(sc, MirExpr::Bool(false)) {
                    continue;
                }
                let mut loop_bounds = cur_bounds.clone();
                extract_bounds_from_expr(&sc, &mut loop_bounds);
                for v in &init_non_neg {
                    if stmt_monotonically_inc(&body, v) {
                        loop_bounds.set_lo(v, 0);
                    }
                }
                out.push(MirStmt::While {
                    cond: sc,
                    invariant,
                    body: simplify_stmts(body, &loop_bounds),
                });
            }
            MirStmt::Prove(e) => {
                out.push(MirStmt::Prove(simplify_expr(e, &cur_bounds)));
            }
            MirStmt::Decreases(e) => {
                out.push(MirStmt::Decreases(simplify_expr(e, &cur_bounds)));
            }
            MirStmt::UnsafeBlock(body) => {
                out.push(MirStmt::UnsafeBlock(simplify_stmts(body, &cur_bounds)));
            }
            MirStmt::Break => {
                out.push(MirStmt::Break);
                break;
            }
            MirStmt::Continue => {
                out.push(MirStmt::Continue);
                break;
            }
        }
    }
    out
}

/// 블록 로컬 불변 변수 복사 전파 (`let c = x;` 제거 및 `c -> x` 치환)
/// - `x`가 이후 문장에서 변경되거나 `c`가 재선언되는 경우, `c`가 그 이후에 읽히지 않을 때만 안전하게 치환·제거한다.
fn subst_var_in_expr(e: &MirExpr, from: &str, to: &str) -> MirExpr {
    match e {
        MirExpr::Var(n) if n == from => MirExpr::Var(to.to_string()),
        MirExpr::Unary(op, inner) => MirExpr::Unary(*op, Box::new(subst_var_in_expr(inner, from, to))),
        MirExpr::Binary(op, l, r) => MirExpr::Binary(
            *op,
            Box::new(subst_var_in_expr(l, from, to)),
            Box::new(subst_var_in_expr(r, from, to)),
        ),
        MirExpr::Call(callee, args) => MirExpr::Call(
            callee.clone(),
            args.iter().map(|a| subst_var_in_expr(a, from, to)).collect(),
        ),
        MirExpr::OkVal(inner) => MirExpr::OkVal(Box::new(subst_var_in_expr(inner, from, to))),
        MirExpr::Try(inner) => MirExpr::Try(Box::new(subst_var_in_expr(inner, from, to))),
        other => other.clone(),
    }
}

fn expr_reads_var(e: &MirExpr, var: &str) -> bool {
    match e {
        MirExpr::Var(n) => n == var,
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            expr_reads_var(inner, var)
        }
        MirExpr::Binary(_, l, r) => expr_reads_var(l, var) || expr_reads_var(r, var),
        MirExpr::Call(_, args) => args.iter().any(|a| expr_reads_var(a, var)),
        _ => false,
    }
}

fn stmt_reads_var(st: &MirStmt, var: &str) -> bool {
    match st {
        MirStmt::Let { value, .. }
        | MirStmt::Assign { value, .. }
        | MirStmt::ExprStmt(value)
        | MirStmt::Return(Some(value)) => expr_reads_var(value, var),
        MirStmt::Return(None) => false,
        MirStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            expr_reads_var(cond, var)
                || then_body.iter().any(|s| stmt_reads_var(s, var))
                || else_body.iter().any(|s| stmt_reads_var(s, var))
        }
        MirStmt::While { cond, body, .. } => {
            expr_reads_var(cond, var) || body.iter().any(|s| stmt_reads_var(s, var))
        }
        MirStmt::Prove(e) | MirStmt::Decreases(e) => expr_reads_var(e, var),
        MirStmt::UnsafeBlock(body) => body.iter().any(|s| stmt_reads_var(s, var)),
        MirStmt::Break | MirStmt::Continue => false,
    }
}

fn stmt_writes_or_shadows_var(st: &MirStmt, var: &str) -> bool {
    match st {
        MirStmt::Let { name, .. } | MirStmt::Assign { name, .. } if name == var => true,
        MirStmt::If {
            then_body,
            else_body,
            ..
        } => {
            then_body.iter().any(|s| stmt_writes_or_shadows_var(s, var))
                || else_body.iter().any(|s| stmt_writes_or_shadows_var(s, var))
        }
        MirStmt::While { body, .. } | MirStmt::UnsafeBlock(body) => {
            body.iter().any(|s| stmt_writes_or_shadows_var(s, var))
        }
        _ => false,
    }
}

fn subst_var_in_stmt(st: &mut MirStmt, from: &str, to: &str) {
    match st {
        MirStmt::Let { value, .. }
        | MirStmt::Assign { value, .. }
        | MirStmt::ExprStmt(value)
        | MirStmt::Return(Some(value))
        | MirStmt::Prove(value)
        | MirStmt::Decreases(value) => {
            *value = subst_var_in_expr(value, from, to);
        }
        MirStmt::Return(None) | MirStmt::Break | MirStmt::Continue => {}
        MirStmt::UnsafeBlock(body) => {
            for s in body {
                subst_var_in_stmt(s, from, to);
            }
        }
        MirStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            *cond = subst_var_in_expr(cond, from, to);
            for s in then_body {
                subst_var_in_stmt(s, from, to);
            }
            for s in else_body {
                subst_var_in_stmt(s, from, to);
            }
        }
        MirStmt::While { cond, body, .. } => {
            *cond = subst_var_in_expr(cond, from, to);
            for s in body {
                subst_var_in_stmt(s, from, to);
            }
        }
    }
}

fn can_replace_copy_after(from: &str, to: &str, rest: &[MirStmt]) -> bool {
    let mut blocked = false;
    for st in rest {
        if blocked {
            if stmt_reads_var(st, from) {
                return false;
            }
            continue;
        }
        match st {
            MirStmt::Assign { name, .. } | MirStmt::Let { name, .. }
                if name == to || name == from =>
            {
                // 현재 문장의 RHS는 변경 전 값 기준이므로 허용하되, 이후 문장에서는 차단
                blocked = true;
            }
            MirStmt::If { .. } | MirStmt::While { .. }
                if stmt_writes_or_shadows_var(st, to) || stmt_writes_or_shadows_var(st, from) =>
            {
                if stmt_reads_var(st, from) {
                    return false;
                }
                blocked = true;
            }
            _ => {}
        }
    }
    true
}

fn propagate_copies_in_stmts(stmts: Vec<MirStmt>) -> Vec<MirStmt> {
    // 먼저 중첩 블록 내부 복사 전파
    let mut work: Vec<MirStmt> = stmts
        .into_iter()
        .map(|st| match st {
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => MirStmt::If {
                cond,
                then_body: propagate_copies_in_stmts(then_body),
                else_body: propagate_copies_in_stmts(else_body),
            },
            MirStmt::While {
                cond,
                invariant,
                body,
            } => MirStmt::While {
                cond,
                invariant,
                body: propagate_copies_in_stmts(body),
            },
            other => other,
        })
        .collect();

    let mut out = Vec::with_capacity(work.len());
    let mut i = 0;
    while i < work.len() {
        let copy_pair = match &work[i] {
            MirStmt::Let {
                name,
                mutable: false,
                value: MirExpr::Var(src),
                ..
            } if name != src => Some((name.clone(), src.clone())),
            _ => None,
        };
        if let Some((from, to)) = copy_pair {
            if can_replace_copy_after(&from, &to, &work[i + 1..]) {
                for st in &mut work[i + 1..] {
                    match st {
                        MirStmt::Assign { name, value } | MirStmt::Let { name, value, .. }
                            if name == &to || name == &from =>
                        {
                            *value = subst_var_in_expr(value, &from, &to);
                            break;
                        }
                        MirStmt::If { .. } | MirStmt::While { .. }
                            if stmt_writes_or_shadows_var(st, &to)
                                || stmt_writes_or_shadows_var(st, &from) =>
                        {
                            break;
                        }
                        _ => subst_var_in_stmt(st, &from, &to),
                    }
                }
                i += 1;
                continue;
            }
        }
        out.push(work[i].clone());
        i += 1;
    }
    out
}

fn negate_cond_expr(cond: &MirExpr) -> MirExpr {
    match cond {
        MirExpr::Binary(op, l, r) => {
            let neg_op = match op {
                MirBinOp::Le => Some(MirBinOp::Gt),
                MirBinOp::Lt => Some(MirBinOp::Ge),
                MirBinOp::Ge => Some(MirBinOp::Lt),
                MirBinOp::Gt => Some(MirBinOp::Le),
                MirBinOp::Eq => Some(MirBinOp::Ne),
                MirBinOp::Ne => Some(MirBinOp::Eq),
                _ => None,
            };
            if let Some(nop) = neg_op {
                MirExpr::Binary(nop, l.clone(), r.clone())
            } else {
                MirExpr::Unary(MirUnaryOp::Not, Box::new(cond.clone()))
            }
        }
        MirExpr::Unary(MirUnaryOp::Not, inner) => inner.as_ref().clone(),
        other => MirExpr::Unary(MirUnaryOp::Not, Box::new(other.clone())),
    }
}

/// 결합 법칙이 성립하는 이진 자기 재귀(`return self(e1) + self(e2);`)를 누적기 루프(TRE)로 변환한다.
/// - 함수 호출 횟수를 절반 가까이 줄이고 기저 조건의 Shrink-Wrapping을 그대로 유지한다.
fn try_associative_tre(f: &mut MirFunction) -> bool {
    let is_pure = f.effects.len() == 1 && f.effects[0] == EffectKind::Pure;
    if !is_pure || f.params.len() != 1 || f.body.len() != 2 {
        return false;
    }
    let p_name = &f.params[0].name;
    let acc_name = "__tre_acc";
    if p_name == acc_name {
        return false;
    }

    let (cond, base_expr) = match &f.body[0] {
        MirStmt::If {
            cond,
            then_body,
            else_body,
        } if else_body.is_empty() && then_body.len() == 1 => {
            if let MirStmt::Return(Some(base)) = &then_body[0] {
                if expr_calls_name(cond, &f.name) || expr_calls_name(base, &f.name) {
                    return false;
                }
                (cond.clone(), base.clone())
            } else {
                return false;
            }
        }
        _ => return false,
    };

    let (e1, e2) = match &f.body[1] {
        MirStmt::Return(Some(MirExpr::Binary(MirBinOp::Add, l, r))) => match (l.as_ref(), r.as_ref()) {
            (MirExpr::Call(c1, a1), MirExpr::Call(c2, a2))
                if c1 == &f.name && c2 == &f.name && a1.len() == 1 && a2.len() == 1 =>
            {
                if expr_calls_name(&a1[0], &f.name) || expr_calls_name(&a2[0], &f.name) {
                    return false;
                }
                (a1[0].clone(), a2[0].clone())
            }
            _ => return false,
        },
        _ => return false,
    };

    let loop_cond = negate_cond_expr(&cond);
    f.body = vec![
        MirStmt::If {
            cond,
            then_body: vec![MirStmt::Return(Some(base_expr.clone()))],
            else_body: vec![],
        },
        MirStmt::Let {
            name: acc_name.to_string(),
            mutable: true,
            ty: None,
            value: MirExpr::Int(0),
        },
        MirStmt::While {
            cond: loop_cond,
            invariant: None,
            body: vec![
                MirStmt::Assign {
                    name: acc_name.to_string(),
                    value: MirExpr::Binary(
                        MirBinOp::Add,
                        Box::new(MirExpr::Var(acc_name.to_string())),
                        Box::new(MirExpr::Call(f.name.clone(), vec![e1])),
                    ),
                },
                MirStmt::Assign {
                    name: p_name.clone(),
                    value: e2,
                },
            ],
        },
        MirStmt::Return(Some(MirExpr::Binary(
            MirBinOp::Add,
            Box::new(MirExpr::Var(acc_name.to_string())),
            Box::new(base_expr),
        ))),
    ];
    true
}

/// 일반 꼬리 재귀 등차수열 합 패턴을 O(1) 닫힌 수식으로 축약한다.
/// 패턴: `if n <= 0 { return acc; } return self(n - 1, acc + n);`
/// -> `if n <= 0 { return acc; } return acc + shr(n * (n + 1), 1);`
fn try_reduce_tail_arith_sum(f: &mut MirFunction) -> bool {
    let is_pure = f.effects.len() == 1 && f.effects[0] == EffectKind::Pure;
    if !is_pure || f.params.len() != 2 || f.body.len() != 2 {
        return false;
    }
    let p_n = &f.params[0].name;
    let p_acc = &f.params[1].name;

    let cond_ok = match &f.body[0] {
        MirStmt::If {
            cond: MirExpr::Binary(MirBinOp::Le | MirBinOp::Eq, l, r),
            then_body,
            else_body,
        } if else_body.is_empty() && then_body.len() == 1 => {
            matches!(l.as_ref(), MirExpr::Var(v) if v == p_n)
                && matches!(r.as_ref(), MirExpr::Int(0))
                && matches!(&then_body[0], MirStmt::Return(Some(MirExpr::Var(v))) if v == p_acc)
        }
        _ => false,
    };
    if !cond_ok {
        return false;
    }

    let call_ok = match &f.body[1] {
        MirStmt::Return(Some(MirExpr::Call(callee, args)))
            if callee == &f.name && args.len() == 2 =>
        {
            let dec_ok = matches!(
                &args[0],
                MirExpr::Binary(MirBinOp::Sub, l, r)
                    if matches!(l.as_ref(), MirExpr::Var(v) if v == p_n)
                        && matches!(r.as_ref(), MirExpr::Int(1))
            );
            let add_ok = matches!(
                &args[1],
                MirExpr::Binary(MirBinOp::Add, l, r)
                    if (matches!(l.as_ref(), MirExpr::Var(v) if v == p_acc)
                        && matches!(r.as_ref(), MirExpr::Var(v) if v == p_n))
                        || (matches!(l.as_ref(), MirExpr::Var(v) if v == p_n)
                            && matches!(r.as_ref(), MirExpr::Var(v) if v == p_acc))
            );
            dec_ok && add_ok
        }
        _ => false,
    };
    if !call_ok {
        return false;
    }

    let closed_form = MirExpr::Binary(
        MirBinOp::Add,
        Box::new(MirExpr::Var(p_acc.clone())),
        Box::new(MirExpr::Call(
            "shr".to_string(),
            vec![
                MirExpr::Binary(
                    MirBinOp::Mul,
                    Box::new(MirExpr::Var(p_n.clone())),
                    Box::new(MirExpr::Binary(
                        MirBinOp::Add,
                        Box::new(MirExpr::Var(p_n.clone())),
                        Box::new(MirExpr::Int(1)),
                    )),
                ),
                MirExpr::Int(1),
            ],
        )),
    );
    f.body[1] = MirStmt::Return(Some(closed_form));
    true
}

/// 모듈 내 모든 함수에 인라이닝·상수폴딩·강도축소·CGO·SCEV 최적화 패스를 적용한다.
pub fn optimize_module(module: &MirModule) -> OptModule {
    // Pass 1: 소형 순수 단일 반환 함수 인라이닝 후보 수집
    let mut cands: HashMap<String, InlineCand> = HashMap::new();
    for f in &module.functions {
        let is_pure = f.effects.len() == 1 && f.effects[0] == EffectKind::Pure;
        if is_pure && f.params.len() <= 4 && f.body.len() == 1 {
            if let MirStmt::Return(Some(ref ret_expr)) = f.body[0] {
                if !expr_calls_name(ret_expr, &f.name) {
                    cands.insert(
                        f.name.clone(),
                        InlineCand {
                            params: f.params.iter().map(|p| p.name.clone()).collect(),
                            expr: ret_expr.clone(),
                        },
                    );
                }
            }
        }
    }

    let mut funcs = Vec::with_capacity(module.functions.len());
    for orig in &module.functions {
        let mut f = orig.clone();
        let mut bounds = BoundsInfo::default();
        for req in &f.requires {
            extract_bounds_from_expr(req, &mut bounds);
        }

        // 인라이닝(2회) + 복사전파/상수폴딩/CGO/DCE 고정점(4회) + SCEV + 결합 법칙 TRE
        for _ in 0..2 {
            f.body = inline_in_stmts(f.body, &cands);
        }
        for _ in 0..4 {
            f.body = simplify_stmts(f.body, &bounds);
            f.body = propagate_copies_in_stmts(f.body);
        }
        if !try_reduce_tail_arith_sum(&mut f) {
            try_associative_tre(&mut f);
        }

        let mut non_zero_vars = HashSet::new();
        for var in bounds.num.keys() {
            if bounds.is_non_zero_var(var) {
                non_zero_vars.insert(var.clone());
            }
        }
        funcs.push(OptFunc {
            func: f,
            non_zero_vars,
        });
    }

    OptModule {
        name: module.name.clone(),
        funcs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sn_mir::{MirParam, MirTransport, MirType};

    fn make_module(funcs: Vec<MirFunction>) -> MirModule {
        MirModule {
            name: "opt_test".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: funcs,
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        }
    }

    #[test]
    fn folds_constants_and_eliminates_dead_branch() {
        let f = MirFunction {
            name: "calc".into(),
            is_pub: true,
            params: vec![],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![MirStmt::If {
                cond: MirExpr::Binary(MirBinOp::Lt, Box::new(MirExpr::Int(2)), Box::new(MirExpr::Int(5))),
                then_body: vec![
                    MirStmt::Return(Some(MirExpr::Binary(
                        MirBinOp::Add,
                        Box::new(MirExpr::Int(40)),
                        Box::new(MirExpr::Int(2)),
                    ))),
                    MirStmt::Return(Some(MirExpr::Int(999))),
                ],
                else_body: vec![MirStmt::Return(Some(MirExpr::Int(0)))],
            }],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt = optimize_module(&make_module(vec![f]));
        assert_eq!(opt.funcs[0].func.body.len(), 1);
        assert_eq!(opt.funcs[0].func.body[0], MirStmt::Return(Some(MirExpr::Int(42))));
    }

    #[test]
    fn cgo_eliminates_abs_clamp_and_strength_reduces_div_rem() {
        let f = MirFunction {
            name: "cgo".into(),
            is_pub: true,
            params: vec![
                MirParam { name: "x".into(), ty: MirType::I64 },
                MirParam { name: "d".into(), ty: MirType::I64 },
            ],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![
                MirExpr::Binary(
                    MirBinOp::And,
                    Box::new(MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(0)))),
                    Box::new(MirExpr::Binary(MirBinOp::Le, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(100)))),
                ),
                MirExpr::Binary(MirBinOp::Gt, Box::new(MirExpr::Var("d".into())), Box::new(MirExpr::Int(0))),
            ],
            ensures: vec![],
            body: vec![MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Add,
                Box::new(MirExpr::Call("clamp".into(), vec![
                    MirExpr::Call("abs".into(), vec![MirExpr::Var("x".into())]),
                    MirExpr::Int(0),
                    MirExpr::Int(100),
                ])),
                Box::new(MirExpr::Binary(
                    MirBinOp::Add,
                    Box::new(MirExpr::Binary(MirBinOp::Div, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(8)))),
                    Box::new(MirExpr::Binary(MirBinOp::Rem, Box::new(MirExpr::Var("x".into())), Box::new(MirExpr::Int(16)))),
                )),
            )))],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt = optimize_module(&make_module(vec![f]));
        let body_dbg = format!("{:?}", opt.funcs[0].func.body);
        assert!(!body_dbg.contains("\"abs\""), "abs 소거 실패: {body_dbg}");
        assert!(!body_dbg.contains("\"clamp\""), "clamp 소거 실패: {body_dbg}");
        assert!(body_dbg.contains("\"shr\""), "div 8 -> shr 실패: {body_dbg}");
        assert!(body_dbg.contains("\"bit_and\""), "rem 16 -> bit_and 실패: {body_dbg}");
        assert!(opt.funcs[0].non_zero_vars.contains("d"), "d non_zero 추출 실패");
    }

    #[test]
    fn inlines_small_pure_helper() {
        let helper = MirFunction {
            name: "dbl".into(),
            is_pub: true,
            params: vec![MirParam { name: "v".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![MirStmt::Return(Some(MirExpr::Binary(
                MirBinOp::Mul,
                Box::new(MirExpr::Var("v".into())),
                Box::new(MirExpr::Int(2)),
            )))],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let caller = MirFunction {
            name: "main".into(),
            is_pub: true,
            params: vec![MirParam { name: "x".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![MirStmt::Return(Some(MirExpr::Call("dbl".into(), vec![MirExpr::Var("x".into())])))],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt = optimize_module(&make_module(vec![helper, caller]));
        let dbg = format!("{:?}", opt.funcs[1].func.body);
        assert!(dbg.contains("\"shl\""), "인라이닝 + *2 -> shl 실패: {dbg}");
    }

    #[test]
    fn reduces_tail_arithmetic_sum_to_closed_form() {
        let tail = MirFunction {
            name: "tail_sum".into(),
            is_pub: true,
            params: vec![
                MirParam { name: "n".into(), ty: MirType::I64 },
                MirParam { name: "acc".into(), ty: MirType::I64 },
            ],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![
                MirStmt::If {
                    cond: MirExpr::Binary(MirBinOp::Le, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(0))),
                    then_body: vec![MirStmt::Return(Some(MirExpr::Var("acc".into())))],
                    else_body: vec![],
                },
                MirStmt::Return(Some(MirExpr::Call(
                    "tail_sum".into(),
                    vec![
                        MirExpr::Binary(MirBinOp::Sub, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(1))),
                        MirExpr::Binary(MirBinOp::Add, Box::new(MirExpr::Var("acc".into())), Box::new(MirExpr::Var("n".into()))),
                    ],
                ))),
            ],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt = optimize_module(&make_module(vec![tail]));
        let dbg = format!("{:?}", opt.funcs[0].func.body);
        assert!(dbg.contains("\"shr\""), "꼬리 재귀 등차수열 축약 실패: {dbg}");
        assert!(!dbg.contains("Call(\"tail_sum\""), "재귀 호출 잔존: {dbg}");
    }

    #[test]
    fn propagates_immutable_var_copies() {
        let f = MirFunction {
            name: "copy_prop".into(),
            is_pub: true,
            params: vec![MirParam { name: "n".into(), ty: MirType::I64 }],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(0)))],
            ensures: vec![],
            body: vec![
                MirStmt::Let { name: "i".into(), mutable: true, ty: None, value: MirExpr::Int(0) },
                MirStmt::Let { name: "acc".into(), mutable: true, ty: None, value: MirExpr::Int(0) },
                MirStmt::While {
                    cond: MirExpr::Binary(MirBinOp::Lt, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Var("n".into()))),
                    invariant: None,
                    body: vec![
                        MirStmt::Let { name: "c".into(), mutable: false, ty: None, value: MirExpr::Var("i".into()) },
                        MirStmt::Let { name: "a".into(), mutable: false, ty: None, value: MirExpr::Var("c".into()) },
                        MirStmt::Assign {
                            name: "acc".into(),
                            value: MirExpr::Binary(
                                MirBinOp::Add,
                                Box::new(MirExpr::Var("acc".into())),
                                Box::new(MirExpr::Binary(MirBinOp::Add, Box::new(MirExpr::Var("c".into())), Box::new(MirExpr::Var("a".into())))),
                            ),
                        },
                        MirStmt::Assign {
                            name: "i".into(),
                            value: MirExpr::Binary(MirBinOp::Add, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Int(1))),
                        },
                    ],
                },
                MirStmt::Return(Some(MirExpr::Var("acc".into()))),
            ],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt = optimize_module(&make_module(vec![f]));
        let dbg = format!("{:?}", opt.funcs[0].func.body);
        assert!(!dbg.contains("name: \"c\""), "불변 복사 변수 c가 제거되지 않음: {dbg}");
        assert!(!dbg.contains("name: \"a\""), "연쇄 복사 변수 a가 제거되지 않음: {dbg}");

        // 변경 이후 읽히는 복사본은 보존되어야 한다.
        let unsafe_f = MirFunction {
            name: "copy_keep".into(),
            is_pub: true,
            params: vec![],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![
                MirStmt::Let { name: "x".into(), mutable: true, ty: None, value: MirExpr::Int(1) },
                MirStmt::Let { name: "c".into(), mutable: false, ty: None, value: MirExpr::Var("x".into()) },
                MirStmt::Assign { name: "x".into(), value: MirExpr::Int(2) },
                MirStmt::Return(Some(MirExpr::Var("c".into()))),
            ],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt2 = optimize_module(&make_module(vec![unsafe_f]));
        let dbg2 = format!("{:?}", opt2.funcs[0].func.body);
        assert!(dbg2.contains("name: \"c\""), "변경 후 읽히는 복사본 c가 잘못 제거됨: {dbg2}");
    }

    #[test]
    fn applies_associative_tre_to_binary_recursion() {
        let fib = MirFunction {
            name: "fib".into(),
            is_pub: true,
            params: vec![MirParam { name: "n".into(), ty: MirType::I32 }],
            ret_type: MirType::I32,
            effects: vec![EffectKind::Pure],
            requires: vec![],
            ensures: vec![],
            body: vec![
                MirStmt::If {
                    cond: MirExpr::Binary(MirBinOp::Le, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(1))),
                    then_body: vec![MirStmt::Return(Some(MirExpr::Var("n".into())))],
                    else_body: vec![],
                },
                MirStmt::Return(Some(MirExpr::Binary(
                    MirBinOp::Add,
                    Box::new(MirExpr::Call("fib".into(), vec![MirExpr::Binary(MirBinOp::Sub, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(1)))])),
                    Box::new(MirExpr::Call("fib".into(), vec![MirExpr::Binary(MirBinOp::Sub, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(2)))])),
                ))),
            ],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let opt = optimize_module(&make_module(vec![fib]));
        let dbg = format!("{:?}", opt.funcs[0].func.body);
        assert!(dbg.contains("__tre_acc"), "누적기 변수가 생성되지 않음: {dbg}");
        assert!(dbg.contains("While"), "TRE 루프 변환 실패: {dbg}");
        assert_eq!(dbg.matches("Call(\"fib\"").count(), 1, "재귀 호출이 1개로 줄어들지 않음: {dbg}");
    }
}
