//! 정수 구간 추상 도메인(`Interval`) 및 경로 민감 제약 전파

use std::collections::HashMap;

use sn_mir::{MirBinOp, MirExpr, MirUnaryOp};

use crate::config::{INTERVAL_MAX, INTERVAL_MIN};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
    pub min: i128,
    pub max: i128,
}

impl Interval {
    pub const TOP: Self = Self {
        min: INTERVAL_MIN,
        max: INTERVAL_MAX,
    };

    pub fn exact(v: i128) -> Self {
        let c = v.clamp(INTERVAL_MIN, INTERVAL_MAX);
        Self { min: c, max: c }
    }

    pub fn range(min: i128, max: i128) -> Self {
        Self {
            min: min.clamp(INTERVAL_MIN, INTERVAL_MAX),
            max: max.clamp(INTERVAL_MIN, INTERVAL_MAX),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.min > self.max
    }

    pub fn contains_zero(&self) -> bool {
        self.min <= 0 && self.max >= 0
    }

    pub fn intersect(&self, other: Self) -> Self {
        Self {
            min: self.min.max(other.min),
            max: self.max.min(other.max),
        }
    }

    pub fn join(&self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return *self;
        }
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn add(self, rhs: Self) -> Self {
        Self::range(self.min.saturating_add(rhs.min), self.max.saturating_add(rhs.max))
    }

    pub fn sub(self, rhs: Self) -> Self {
        Self::range(self.min.saturating_sub(rhs.max), self.max.saturating_sub(rhs.min))
    }

    pub fn neg(self) -> Self {
        Self::range(self.max.saturating_neg(), self.min.saturating_neg())
    }

    pub fn mul(self, rhs: Self) -> Self {
        let c1 = self.min.saturating_mul(rhs.min);
        let c2 = self.min.saturating_mul(rhs.max);
        let c3 = self.max.saturating_mul(rhs.min);
        let c4 = self.max.saturating_mul(rhs.max);
        Self::range(c1.min(c2).min(c3.min(c4)), c1.max(c2).max(c3.max(c4)))
    }

    pub fn div(self, rhs: Self) -> Option<Self> {
        if rhs.contains_zero() {
            return None;
        }
        let c1 = self.min / rhs.min;
        let c2 = self.min / rhs.max;
        let c3 = self.max / rhs.min;
        let c4 = self.max / rhs.max;
        Some(Self::range(c1.min(c2).min(c3.min(c4)), c1.max(c2).max(c3.max(c4))))
    }

    pub fn rem(self, rhs: Self) -> Option<Self> {
        if rhs.contains_zero() {
            return None;
        }
        let max_abs = rhs.min.abs().max(rhs.max.abs()).saturating_sub(1);
        if self.min >= 0 {
            Some(Self::range(0, self.max.min(max_abs)))
        } else {
            Some(Self::range(-max_abs, max_abs))
        }
    }
}

/// 변수/필드 키 -> 정수 구간 추상 환경
#[derive(Debug, Clone, Default)]
pub struct AbsEnv {
    pub vars: HashMap<String, Interval>,
    /// 변수 동등성(Symbolic equality): `s.guild_id == guild` 등 간단한 동등 관계 추적
    pub aliases: HashMap<String, String>,
    pub unreachable: bool,
}

impl AbsEnv {
    pub fn get(&self, key: &str) -> Interval {
        self.vars.get(key).copied().unwrap_or(Interval::TOP)
    }

    pub fn set(&mut self, key: String, val: Interval) {
        if val.is_empty() {
            self.unreachable = true;
        }
        self.vars.insert(key, val);
    }

    pub fn join(&self, other: &Self) -> Self {
        if self.unreachable {
            return other.clone();
        }
        if other.unreachable {
            return self.clone();
        }
        let mut vars = HashMap::new();
        for (k, v1) in &self.vars {
            let v2 = other.get(k);
            vars.insert(k.clone(), v1.join(v2));
        }
        for (k, v2) in &other.vars {
            if !vars.contains_key(k) {
                vars.insert(k.clone(), self.get(k).join(*v2));
            }
        }
        let mut aliases = HashMap::new();
        for (k, a1) in &self.aliases {
            if other.aliases.get(k) == Some(a1) {
                aliases.insert(k.clone(), a1.clone());
            }
        }
        Self {
            vars,
            aliases,
            unreachable: false,
        }
    }
}

/// 식을 환경 내 키 이름(`x`, `s.value`)으로 변환한다.
pub fn expr_as_key(e: &MirExpr) -> Option<String> {
    match e {
        MirExpr::Var(n) => Some(n.clone()),
        MirExpr::Field(obj, f) => Some(format!("{}.{f}", expr_as_key(obj)?)),
        _ => None,
    }
}

/// 표현식의 정수 구간을 평가하고, 0 나눗셈 가능성 경고를 수집한다.
pub fn eval_interval(expr: &MirExpr, env: &AbsEnv, div_zero_risks: &mut Vec<String>) -> Interval {
    match expr {
        MirExpr::Int(v) => Interval::exact(*v as i128),
        MirExpr::Bool(b) => Interval::exact(if *b { 1 } else { 0 }),
        MirExpr::Str(_) => Interval::TOP,
        MirExpr::Var(n) => env.get(n),
        MirExpr::Field(obj, f) => {
            if let Some(k) = expr_as_key(obj) {
                env.get(&format!("{k}.{f}"))
            } else {
                Interval::TOP
            }
        }
        MirExpr::Unary(MirUnaryOp::Neg, inner) => eval_interval(inner, env, div_zero_risks).neg(),
        MirExpr::Unary(MirUnaryOp::Not, _) => Interval::range(0, 1),
        MirExpr::Binary(op, l, r) => {
            let lv = eval_interval(l, env, div_zero_risks);
            let rv = eval_interval(r, env, div_zero_risks);
            match op {
                MirBinOp::Add => lv.add(rv),
                MirBinOp::Sub => lv.sub(rv),
                MirBinOp::Mul => lv.mul(rv),
                MirBinOp::Div => match lv.div(rv) {
                    Some(res) => res,
                    None => {
                        div_zero_risks.push("0 나눗셈 가능성이 정적으로 배제되지 않았습니다.".to_string());
                        Interval::TOP
                    }
                },
                MirBinOp::Rem => match lv.rem(rv) {
                    Some(res) => res,
                    None => {
                        div_zero_risks.push("0 나머지(%) 연산 가능성이 정적으로 배제되지 않았습니다.".to_string());
                        Interval::TOP
                    }
                },
                _ => Interval::range(0, 1),
            }
        }
        MirExpr::Call(name, args) => {
            // sanitize_i32(raw, lo, hi) / clamp(x, lo, hi) -> 반환 구간 [lo, hi] 정확 모델링
            if (name == "sanitize_i32" || name == "clamp") && args.len() == 3 {
                let lo = eval_interval(&args[1], env, div_zero_risks);
                let hi = eval_interval(&args[2], env, div_zero_risks);
                return Interval::range(lo.min, hi.max);
            }
            if name == "abs" && args.len() == 1 {
                let v = eval_interval(&args[0], env, div_zero_risks);
                if v.min >= 0 {
                    return v;
                }
                if v.max <= 0 {
                    return Interval::range(v.max.saturating_neg(), v.min.saturating_neg());
                }
                let hi = v.min.saturating_abs().max(v.max.saturating_abs());
                return Interval::range(0, hi);
            }
            if name == "min" && args.len() == 2 {
                let l = eval_interval(&args[0], env, div_zero_risks);
                let r = eval_interval(&args[1], env, div_zero_risks);
                return Interval::range(l.min.min(r.min), l.max.min(r.max));
            }
            if name == "max" && args.len() == 2 {
                let l = eval_interval(&args[0], env, div_zero_risks);
                let r = eval_interval(&args[1], env, div_zero_risks);
                return Interval::range(l.min.max(r.min), l.max.max(r.max));
            }
            Interval::TOP
        }
        MirExpr::OkVal(inner) | MirExpr::Try(inner) => eval_interval(inner, env, div_zero_risks),
        MirExpr::ErrVal(_) | MirExpr::StructInit(_, _) => Interval::TOP,
    }
}

/// 불리언 제약 조건을 환경에 적용해 변수 구간을 좁힌다 (`assume(expr)`).
pub fn assume_constraint(env: &mut AbsEnv, expr: &MirExpr, truth: bool) {
    if env.unreachable {
        return;
    }
    match expr {
        MirExpr::Unary(MirUnaryOp::Not, inner) => assume_constraint(env, inner, !truth),
        MirExpr::Binary(MirBinOp::And, l, r) if truth => {
            assume_constraint(env, l, true);
            assume_constraint(env, r, true);
        }
        MirExpr::Binary(MirBinOp::Or, l, r) if !truth => {
            assume_constraint(env, l, false);
            assume_constraint(env, r, false);
        }
        MirExpr::Binary(MirBinOp::Or, l, r) if truth => {
            let mut e1 = env.clone();
            let mut e2 = env.clone();
            assume_constraint(&mut e1, l, true);
            assume_constraint(&mut e2, r, true);
            *env = e1.join(&e2);
        }
        MirExpr::Binary(op, l, r) => {
            let eff_op = if truth { *op } else { invert_cmp(*op) };
            let mut dummy = Vec::new();
            let lv = eval_interval(l, env, &mut dummy);
            let rv = eval_interval(r, env, &mut dummy);

            if let (Some(lk), Some(rk)) = (expr_as_key(l), expr_as_key(r)) {
                if eff_op == MirBinOp::Eq {
                    env.aliases.insert(lk.clone(), rk.clone());
                }
            }
            if let Some(lk) = expr_as_key(l) {
                let narrowed = narrow_left(eff_op, lv, rv);
                env.set(lk, narrowed);
            }
            if let Some(rk) = expr_as_key(r) {
                let flipped = flip_cmp(eff_op);
                let narrowed = narrow_left(flipped, rv, lv);
                env.set(rk, narrowed);
            }
        }
        _ => {}
    }
}

fn invert_cmp(op: MirBinOp) -> MirBinOp {
    match op {
        MirBinOp::Eq => MirBinOp::Ne,
        MirBinOp::Ne => MirBinOp::Eq,
        MirBinOp::Lt => MirBinOp::Ge,
        MirBinOp::Le => MirBinOp::Gt,
        MirBinOp::Gt => MirBinOp::Le,
        MirBinOp::Ge => MirBinOp::Lt,
        other => other,
    }
}

fn flip_cmp(op: MirBinOp) -> MirBinOp {
    match op {
        MirBinOp::Lt => MirBinOp::Gt,
        MirBinOp::Le => MirBinOp::Ge,
        MirBinOp::Gt => MirBinOp::Lt,
        MirBinOp::Ge => MirBinOp::Le,
        other => other,
    }
}

fn narrow_left(op: MirBinOp, lv: Interval, rv: Interval) -> Interval {
    let bound = match op {
        MirBinOp::Lt => Interval::range(INTERVAL_MIN, rv.max.saturating_sub(1)),
        MirBinOp::Le => Interval::range(INTERVAL_MIN, rv.max),
        MirBinOp::Gt => Interval::range(rv.min.saturating_add(1), INTERVAL_MAX),
        MirBinOp::Ge => Interval::range(rv.min, INTERVAL_MAX),
        MirBinOp::Eq => rv,
        MirBinOp::Ne if rv.min == rv.max => {
            if lv.min == rv.min {
                Interval::range(lv.min.saturating_add(1), lv.max)
            } else if lv.max == rv.max {
                Interval::range(lv.min, lv.max.saturating_sub(1))
            } else {
                lv
            }
        }
        _ => lv,
    };
    lv.intersect(bound)
}

/// 추상 환경이 불리언 계약식을 수학적으로 함의(`Proved`), 반증(`Refuted`), 미정(`Unknown`) 판정한다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriBool {
    Proved,
    Refuted(String),
    Unknown(String),
}

pub fn check_predicate(expr: &MirExpr, env: &AbsEnv) -> TriBool {
    match expr {
        MirExpr::Bool(true) => TriBool::Proved,
        MirExpr::Bool(false) => TriBool::Refuted("거짓 상수(false) 계약입니다.".to_string()),
        MirExpr::Unary(MirUnaryOp::Not, inner) => match check_predicate(inner, env) {
            TriBool::Proved => TriBool::Refuted("부정(!) 계약이 항상 거짓입니다.".to_string()),
            TriBool::Refuted(_) => TriBool::Proved,
            TriBool::Unknown(m) => TriBool::Unknown(m),
        },
        MirExpr::Binary(MirBinOp::And, l, r) => {
            let lr = check_predicate(l, env);
            if let TriBool::Refuted(m) = lr {
                return TriBool::Refuted(m);
            }
            let rr = check_predicate(r, env);
            if let TriBool::Refuted(m) = rr {
                return TriBool::Refuted(m);
            }
            match (lr, rr) {
                (TriBool::Proved, TriBool::Proved) => TriBool::Proved,
                (TriBool::Unknown(m), _) | (_, TriBool::Unknown(m)) => TriBool::Unknown(m),
                _ => TriBool::Unknown("복합 && 계약 일부가 미정입니다.".to_string()),
            }
        }
        MirExpr::Binary(MirBinOp::Or, l, r) => {
            let lr = check_predicate(l, env);
            if lr == TriBool::Proved {
                return TriBool::Proved;
            }
            let rr = check_predicate(r, env);
            if rr == TriBool::Proved {
                return TriBool::Proved;
            }
            match (lr, rr) {
                (TriBool::Refuted(m1), TriBool::Refuted(m2)) => {
                    TriBool::Refuted(format!("{m1} / {m2}"))
                }
                _ => TriBool::Unknown("복합 || 계약을 정적으로 확정할 수 없습니다.".to_string()),
            }
        }
        MirExpr::Binary(op, l, r) => {
            // 동등성 심볼릭 별칭 체크 (`s.guild_id == guild`)
            if *op == MirBinOp::Eq {
                if let (Some(lk), Some(rk)) = (expr_as_key(l), expr_as_key(r)) {
                    if lk == rk
                        || env.aliases.get(&lk) == Some(&rk)
                        || env.aliases.get(&rk) == Some(&lk)
                    {
                        return TriBool::Proved;
                    }
                }
            }
            let mut dummy = Vec::new();
            let lv = eval_interval(l, env, &mut dummy);
            let rv = eval_interval(r, env, &mut dummy);
            match op {
                MirBinOp::Le => {
                    if lv.max <= rv.min {
                        TriBool::Proved
                    } else if lv.min > rv.max {
                        TriBool::Refuted(format!("구간 [{}, {}] <= [{}, {}] 위반", lv.min, lv.max, rv.min, rv.max))
                    } else {
                        TriBool::Unknown(format!("구간 [{}, {}] <= [{}, {}] 정적 미확정", lv.min, lv.max, rv.min, rv.max))
                    }
                }
                MirBinOp::Lt => {
                    if lv.max < rv.min {
                        TriBool::Proved
                    } else if lv.min >= rv.max {
                        TriBool::Refuted(format!("구간 [{}, {}] < [{}, {}] 위반", lv.min, lv.max, rv.min, rv.max))
                    } else {
                        TriBool::Unknown(format!("구간 [{}, {}] < [{}, {}] 정적 미확정", lv.min, lv.max, rv.min, rv.max))
                    }
                }
                MirBinOp::Ge => {
                    if lv.min >= rv.max {
                        TriBool::Proved
                    } else if lv.max < rv.min {
                        TriBool::Refuted(format!("구간 [{}, {}] >= [{}, {}] 위반", lv.min, lv.max, rv.min, rv.max))
                    } else {
                        TriBool::Unknown(format!("구간 [{}, {}] >= [{}, {}] 정적 미확정", lv.min, lv.max, rv.min, rv.max))
                    }
                }
                MirBinOp::Gt => {
                    if lv.min > rv.max {
                        TriBool::Proved
                    } else if lv.max <= rv.min {
                        TriBool::Refuted(format!("구간 [{}, {}] > [{}, {}] 위반", lv.min, lv.max, rv.min, rv.max))
                    } else {
                        TriBool::Unknown(format!("구간 [{}, {}] > [{}, {}] 정적 미확정", lv.min, lv.max, rv.min, rv.max))
                    }
                }
                MirBinOp::Eq => {
                    if lv.min == lv.max && rv.min == rv.max && lv.min == rv.min {
                        TriBool::Proved
                    } else if lv.max < rv.min || rv.max < lv.min {
                        TriBool::Refuted(format!("구간 [{}, {}] == [{}, {}] 불가능", lv.min, lv.max, rv.min, rv.max))
                    } else {
                        TriBool::Unknown(format!("구간 [{}, {}] == [{}, {}] 정적 미확정", lv.min, lv.max, rv.min, rv.max))
                    }
                }
                MirBinOp::Ne => {
                    if lv.max < rv.min || rv.max < lv.min {
                        TriBool::Proved
                    } else if lv.min == lv.max && rv.min == rv.max && lv.min == rv.min {
                        TriBool::Refuted(format!("구간 [{}, {}] != [{}, {}] 위반", lv.min, lv.max, rv.min, rv.max))
                    } else {
                        TriBool::Unknown(format!("구간 [{}, {}] != [{}, {}] 정적 미확정", lv.min, lv.max, rv.min, rv.max))
                    }
                }
                _ => TriBool::Unknown("비교/논리식이 아닌 계약 표현식입니다.".to_string()),
            }
        }
        _ => TriBool::Unknown("단순 구간 술어로 환원할 수 없는 계약 표현식입니다.".to_string()),
    }
}
