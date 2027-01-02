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

    pub fn contains(&self, v: i128) -> bool {
        self.min <= v && v <= self.max
    }

    /// 64비트 부호 있는 정수 범위를 벗어나는지 판별해 2의 보수 래핑 건전성을 보장한다.
    fn checked_i64_range(lo: i128, hi: i128) -> Self {
        if lo < i64::MIN as i128 || hi > i64::MAX as i128 {
            Self::TOP
        } else {
            Self::range(lo, hi)
        }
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

    #[allow(clippy::should_implement_trait)]
    pub fn add(self, rhs: Self) -> Self {
        Self::checked_i64_range(self.min.saturating_add(rhs.min), self.max.saturating_add(rhs.max))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, rhs: Self) -> Self {
        Self::checked_i64_range(self.min.saturating_sub(rhs.max), self.max.saturating_sub(rhs.min))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn neg(self) -> Self {
        Self::checked_i64_range(self.max.saturating_neg(), self.min.saturating_neg())
    }

    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, rhs: Self) -> Self {
        let c1 = self.min.saturating_mul(rhs.min);
        let c2 = self.min.saturating_mul(rhs.max);
        let c3 = self.max.saturating_mul(rhs.min);
        let c4 = self.max.saturating_mul(rhs.max);
        Self::checked_i64_range(c1.min(c2).min(c3.min(c4)), c1.max(c2).max(c3.max(c4)))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn div(self, rhs: Self) -> Result<Self, &'static str> {
        if rhs.contains_zero() {
            return Err("0 나눗셈 가능성이 정적으로 배제되지 않았습니다.");
        }
        // x86-64 idiv 하드웨어 예외(#DE): i64::MIN / -1 차단
        if self.min <= INTERVAL_MIN && rhs.contains(-1) {
            return Err("정수 나눗셈 오버플로우(i64::MIN / -1) 가능성이 정적으로 배제되지 않았습니다.");
        }
        let c1 = self.min / rhs.min;
        let c2 = self.min / rhs.max;
        let c3 = self.max / rhs.min;
        let c4 = self.max / rhs.max;
        Ok(Self::checked_i64_range(
            c1.min(c2).min(c3.min(c4)),
            c1.max(c2).max(c3.max(c4)),
        ))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn rem(self, rhs: Self) -> Result<Self, &'static str> {
        if rhs.contains_zero() {
            return Err("0 나머지(%) 연산 가능성이 정적으로 배제되지 않았습니다.");
        }
        if self.min <= INTERVAL_MIN && rhs.contains(-1) {
            return Err("정수 나머지 오버플로우(i64::MIN % -1) 가능성이 정적으로 배제되지 않았습니다.");
        }
        let max_abs = rhs.min.abs().max(rhs.max.abs()).saturating_sub(1);
        if self.min >= 0 {
            Ok(Self::range(0, self.max.min(max_abs)))
        } else {
            Ok(Self::range(-max_abs, max_abs))
        }
    }
}

/// 변수/필드 키 -> 정수 구간 추상 환경
#[derive(Debug, Clone, Default)]
pub struct AbsEnv {
    pub vars: HashMap<String, Interval>,
    /// 변수 동등성(Symbolic equality): `s.guild_id == guild` 등 간단한 동등 관계 추적
    pub aliases: HashMap<String, String>,
    /// 차분 제약(Difference-Bound): `(a, b) -> c`는 `a - b <= c`를 의미한다.
    pub diffs: HashMap<(String, String), i128>,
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

    pub fn kill_var(&mut self, var: &str) {
        self.aliases.retain(|k, v| k != var && v != var);
        self.diffs.retain(|(a, b), _| a != var && b != var);
    }

    /// 차분 제약 `a - b <= c`를 추가하고 1-hop 추이 폐포를 유지한다.
    pub fn add_diff(&mut self, a: &str, b: &str, c: i128) {
        if self.unreachable {
            return;
        }
        if a == b {
            if c < 0 {
                self.unreachable = true;
            }
            return;
        }
        let key = (a.to_string(), b.to_string());
        if let Some(&prev) = self.diffs.get(&key) {
            if prev <= c {
                return;
            }
        }
        if self.diffs.len() >= 256 && !self.diffs.contains_key(&key) {
            return;
        }
        self.diffs.insert(key, c);

        // 역방향 모순 검사: (a - b <= c) && (b - a <= rc) => 0 <= c + rc
        if let Some(&rc) = self.diffs.get(&(b.to_string(), a.to_string())) {
            if c.saturating_add(rc) < 0 {
                self.unreachable = true;
                return;
            }
        }

        // 1-hop 추이 폐포: x - a <= d => x - b <= d + c, b - y <= d => a - y <= c + d
        let mut derived = Vec::new();
        for ((x, y), &d) in &self.diffs {
            if y == a && x != b {
                derived.push((x.clone(), b.to_string(), d.saturating_add(c)));
            }
            if x == b && y != a {
                derived.push((a.to_string(), y.clone(), c.saturating_add(d)));
            }
        }
        for (x, y, bound) in derived {
            if x == y {
                if bound < 0 {
                    self.unreachable = true;
                    return;
                }
                continue;
            }
            let dk = (x, y);
            let tighter = match self.diffs.get(&dk) {
                Some(&old) => bound < old,
                None => self.diffs.len() < 256,
            };
            if tighter {
                if let Some(&rc) = self.diffs.get(&(dk.1.clone(), dk.0.clone())) {
                    if bound.saturating_add(rc) < 0 {
                        self.unreachable = true;
                        return;
                    }
                }
                self.diffs.insert(dk, bound);
            }
        }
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
        let mut diffs = HashMap::new();
        for (k, &c1) in &self.diffs {
            if let Some(&c2) = other.diffs.get(k) {
                diffs.insert(k.clone(), c1.max(c2));
            }
        }
        Self {
            vars,
            aliases,
            diffs,
            unreachable: false,
        }
    }
}

/// 대입식 `dst = expr`에서 도출되는 변수 간 관계형 제약을 `env.diffs`에 기록한다.
pub fn bind_expr_relations(env: &mut AbsEnv, dst: &str, expr: &MirExpr) {
    match expr {
        MirExpr::Var(_) | MirExpr::Field(_, _) => {
            if let Some(src) = expr_as_key(expr) {
                if src != dst {
                    env.add_diff(dst, &src, 0);
                    env.add_diff(&src, dst, 0);
                }
            }
        }
        MirExpr::Call(name, args) if (name == "clamp" || name == "sanitize_i32") && args.len() == 3 => {
            if let Some(lo) = expr_as_key(&args[1]) {
                env.add_diff(&lo, dst, 0); // lo <= dst
            }
            if let Some(hi) = expr_as_key(&args[2]) {
                env.add_diff(dst, &hi, 0); // dst <= hi
            }
        }
        MirExpr::Call(name, args) if name == "min" && args.len() == 2 => {
            if let Some(a) = expr_as_key(&args[0]) {
                env.add_diff(dst, &a, 0);
            }
            if let Some(b) = expr_as_key(&args[1]) {
                env.add_diff(dst, &b, 0);
            }
        }
        MirExpr::Call(name, args) if name == "max" && args.len() == 2 => {
            if let Some(a) = expr_as_key(&args[0]) {
                env.add_diff(&a, dst, 0);
            }
            if let Some(b) = expr_as_key(&args[1]) {
                env.add_diff(&b, dst, 0);
            }
        }
        MirExpr::Binary(MirBinOp::Add, l, r) => {
            if let (Some(y), MirExpr::Int(k)) = (expr_as_key(l), r.as_ref()) {
                if y != dst {
                    env.add_diff(dst, &y, *k as i128);
                    env.add_diff(&y, dst, -(*k as i128));
                }
            } else if let (MirExpr::Int(k), Some(y)) = (l.as_ref(), expr_as_key(r)) {
                if y != dst {
                    env.add_diff(dst, &y, *k as i128);
                    env.add_diff(&y, dst, -(*k as i128));
                }
            }
        }
        MirExpr::Binary(MirBinOp::Sub, l, r) => {
            if let (Some(y), MirExpr::Int(k)) = (expr_as_key(l), r.as_ref()) {
                if y != dst {
                    env.add_diff(dst, &y, -(*k as i128));
                    env.add_diff(&y, dst, *k as i128);
                }
            }
        }
        MirExpr::OkVal(inner) | MirExpr::Try(inner) => bind_expr_relations(env, dst, inner),
        _ => {}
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
        MirExpr::Float(_) => Interval::TOP,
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
                MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv => Interval::TOP,
                MirBinOp::Div => match lv.div(rv) {
                    Ok(res) => res,
                    Err(msg) => {
                        div_zero_risks.push(msg.to_string());
                        Interval::TOP
                    }
                },
                MirBinOp::Rem => match lv.rem(rv) {
                    Ok(res) => res,
                    Err(msg) => {
                        div_zero_risks.push(msg.to_string());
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
                match eff_op {
                    MirBinOp::Eq => {
                        env.aliases.insert(lk.clone(), rk.clone());
                        env.add_diff(&lk, &rk, 0);
                        env.add_diff(&rk, &lk, 0);
                    }
                    MirBinOp::Le => env.add_diff(&lk, &rk, 0),
                    MirBinOp::Lt => env.add_diff(&lk, &rk, -1),
                    MirBinOp::Ge => env.add_diff(&rk, &lk, 0),
                    MirBinOp::Gt => env.add_diff(&rk, &lk, -1),
                    _ => {}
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
            // 관계형 차분 제약(`env.diffs`) 기반 우선 판정
            if let (Some(lk), Some(rk)) = (expr_as_key(l), expr_as_key(r)) {
                if lk == rk {
                    return match op {
                        MirBinOp::Le | MirBinOp::Ge | MirBinOp::Eq => TriBool::Proved,
                        MirBinOp::Lt | MirBinOp::Gt | MirBinOp::Ne => {
                            TriBool::Refuted(format!("자기 비교 '{lk}' 위반"))
                        }
                        _ => TriBool::Unknown("비교 연산자가 아닙니다.".to_string()),
                    };
                }
                let fwd = env.diffs.get(&(lk.clone(), rk.clone())).copied(); // lk - rk <= fwd
                let rev = env.diffs.get(&(rk.clone(), lk.clone())).copied(); // rk - lk <= rev
                match op {
                    MirBinOp::Le => {
                        if let Some(c) = fwd {
                            if c <= 0 { return TriBool::Proved; }
                        }
                        if let Some(r) = rev {
                            if r < 0 { return TriBool::Refuted(format!("관계 제약 {rk} < {lk} 위반")); }
                        }
                    }
                    MirBinOp::Lt => {
                        if let Some(c) = fwd {
                            if c < 0 { return TriBool::Proved; }
                        }
                        if let Some(r) = rev {
                            if r <= 0 { return TriBool::Refuted(format!("관계 제약 {rk} <= {lk} 위반")); }
                        }
                    }
                    MirBinOp::Ge => {
                        if let Some(r) = rev {
                            if r <= 0 { return TriBool::Proved; }
                        }
                        if let Some(c) = fwd {
                            if c < 0 { return TriBool::Refuted(format!("관계 제약 {lk} < {rk} 위반")); }
                        }
                    }
                    MirBinOp::Gt => {
                        if let Some(r) = rev {
                            if r < 0 { return TriBool::Proved; }
                        }
                        if let Some(c) = fwd {
                            if c <= 0 { return TriBool::Refuted(format!("관계 제약 {lk} <= {rk} 위반")); }
                        }
                    }
                    MirBinOp::Eq => {
                        if env.aliases.get(&lk) == Some(&rk)
                            || env.aliases.get(&rk) == Some(&lk)
                            || (fwd.map(|c| c <= 0).unwrap_or(false)
                                && rev.map(|r| r <= 0).unwrap_or(false))
                        {
                            return TriBool::Proved;
                        }
                        if fwd.map(|c| c < 0).unwrap_or(false)
                            || rev.map(|r| r < 0).unwrap_or(false)
                        {
                            return TriBool::Refuted(format!("관계 제약 {lk} != {rk}"));
                        }
                    }
                    MirBinOp::Ne => {
                        if fwd.map(|c| c < 0).unwrap_or(false)
                            || rev.map(|r| r < 0).unwrap_or(false)
                        {
                            return TriBool::Proved;
                        }
                        if env.aliases.get(&lk) == Some(&rk)
                            || env.aliases.get(&rk) == Some(&lk)
                            || (fwd.map(|c| c <= 0).unwrap_or(false)
                                && rev.map(|r| r <= 0).unwrap_or(false))
                        {
                            return TriBool::Refuted(format!("관계 제약 {lk} == {rk}"));
                        }
                    }
                    _ => {}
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
