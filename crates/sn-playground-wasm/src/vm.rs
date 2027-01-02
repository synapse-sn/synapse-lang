//! 샌드박스 바이트코드/AST VM 실행기 (세대 격리 힙 · OWN-ISLAND · TCO · 클로저 · 계약 런타임 검증)

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::builtins_v55::V55State;
use crate::config::*;

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    FnRef(String),
    Closure {
        params: Vec<String>,
        body: Vec<Stmt>,
        captures: HashMap<String, Value>,
        capture_cells: HashMap<String, usize>,
    },
    Struct {
        name: String,
        fields: HashMap<String, Value>,
    },
    Enum {
        enum_name: String,
        variant: String,
        fields: Vec<Value>,
    },
    Array(Vec<Value>),
    Tuple(Vec<Value>),
    Ref(usize),
}

impl Value {
    pub fn as_i64(&self) -> i64 {
        match self {
            Value::Int(v) => *v,
            Value::Float(f) => f.to_bits() as i64,
            Value::Bool(true) => 1,
            Value::Bool(false) => 0,
            _ => 0,
        }
    }

    pub fn as_f64(&self) -> f64 {
        match self {
            Value::Float(f) => *f,
            Value::Int(v) => f64::from_bits(*v as u64),
            Value::Bool(true) => 1.0,
            Value::Bool(false) => 0.0,
            _ => 0.0,
        }
    }

    pub fn as_f64_arith(&self) -> f64 {
        match self {
            Value::Float(f) => *f,
            Value::Int(v) => *v as f64,
            Value::Bool(true) => 1.0,
            Value::Bool(false) => 0.0,
            _ => 0.0,
        }
    }

    pub fn eq_value(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Float(a), Value::Int(b)) => *a == (*b as f64),
            (Value::Int(a), Value::Float(b)) => (*a as f64) == *b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::FnRef(a), Value::FnRef(b)) => a == b,
            (
                Value::Enum { enum_name: e1, variant: v1, fields: f1 },
                Value::Enum { enum_name: e2, variant: v2, fields: f2 },
            ) => {
                e1 == e2
                    && v1 == v2
                    && f1.len() == f2.len()
                    && f1.iter().zip(f2.iter()).all(|(x, y)| x.eq_value(y))
            }
            (Value::Array(a), Value::Array(b)) | (Value::Tuple(a), Value::Tuple(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.eq_value(y))
            }
            (
                Value::Struct { name: n1, fields: f1 },
                Value::Struct { name: n2, fields: f2 },
            ) => {
                n1 == n2
                    && f1.len() == f2.len()
                    && f1.iter().all(|(k, v)| f2.get(k).is_some_and(|ov| v.eq_value(ov)))
            }
            (Value::Ref(a), Value::Ref(b)) => a == b,
            _ => self.as_i64() == other.as_i64(),
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(v) => *v != 0,
            Value::Float(f) => *f != 0.0,
            _ => true,
        }
    }

    /// 값이 점유하는 힙 메모리 크기(바이트)를 추정한다.
    /// 예산 상한(`HEAP_BUDGET`) 또는 중첩 깊이 상한(`MAX_VALUE_DEPTH`) 초과 시 즉시 상한 초과 값을 반환한다.
    pub fn heap_bytes(&self) -> usize {
        self.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 0)
    }

    fn heap_bytes_capped(&self, cap: usize, depth: usize) -> usize {
        if depth > MAX_VALUE_DEPTH {
            return cap;
        }
        match self {
            Value::Int(_) | Value::Float(_) | Value::Bool(_) | Value::Ref(_) => 0,
            Value::Str(s) => VALUE_SLOT_BYTES.saturating_add(s.len()).min(cap),
            Value::FnRef(name) => VALUE_SLOT_BYTES.saturating_add(name.len()).min(cap),
            Value::Array(items) | Value::Tuple(items) => {
                let mut total = VALUE_SLOT_BYTES
                    .saturating_add(items.len().saturating_mul(VALUE_SLOT_BYTES));
                if total >= cap {
                    return cap;
                }
                for it in items {
                    total = total.saturating_add(it.heap_bytes_capped(cap - total, depth + 1));
                    if total >= cap {
                        return cap;
                    }
                }
                total
            }
            Value::Struct { name, fields } => {
                let mut total = VALUE_SLOT_BYTES
                    .saturating_add(name.len())
                    .saturating_add(fields.len().saturating_mul(MAP_ENTRY_BYTES));
                if total >= cap {
                    return cap;
                }
                for (k, v) in fields {
                    total = total
                        .saturating_add(k.len())
                        .saturating_add(v.heap_bytes_capped(cap - total, depth + 1));
                    if total >= cap {
                        return cap;
                    }
                }
                total
            }
            Value::Enum { enum_name, variant, fields } => {
                let mut total = VALUE_SLOT_BYTES
                    .saturating_add(enum_name.len())
                    .saturating_add(variant.len())
                    .saturating_add(fields.len().saturating_mul(VALUE_SLOT_BYTES));
                if total >= cap {
                    return cap;
                }
                for f in fields {
                    total = total.saturating_add(f.heap_bytes_capped(cap - total, depth + 1));
                    if total >= cap {
                        return cap;
                    }
                }
                total
            }
            Value::Closure { params, body, captures, .. } => {
                let mut total = VALUE_SLOT_BYTES
                    .saturating_add(params.len().saturating_mul(MAP_ENTRY_BYTES))
                    .saturating_add(stmt_tree_bytes(body, cap, 0))
                    .saturating_add(captures.len().saturating_mul(MAP_ENTRY_BYTES));
                if total >= cap {
                    return cap;
                }
                for p in params {
                    total = total.saturating_add(p.len());
                    if total >= cap {
                        return cap;
                    }
                }
                for (k, v) in captures {
                    total = total
                        .saturating_add(k.len())
                        .saturating_add(v.heap_bytes_capped(cap - total, depth + 1));
                    if total >= cap {
                        return cap;
                    }
                }
                total
            }
        }
    }
}

fn stmt_tree_bytes(stmts: &[Stmt], cap: usize, depth: usize) -> usize {
    if depth > MAX_VALUE_DEPTH {
        return cap;
    }
    let mut total = stmts.len().saturating_mul(VALUE_SLOT_BYTES);
    if total >= cap {
        return cap;
    }
    for s in stmts {
        let add = match s {
            Stmt::Let { name, value, .. } => name.len().saturating_add(expr_tree_bytes(value, cap - total, depth + 1)),
            Stmt::LetTuple { names, value, .. } => names
                .iter()
                .fold(0usize, |acc, (n, _)| acc.saturating_add(n.len()))
                .saturating_add(expr_tree_bytes(value, cap - total, depth + 1)),
            Stmt::Assign { name, value, .. } => name.len().saturating_add(expr_tree_bytes(value, cap - total, depth + 1)),
            Stmt::FieldAssign { obj, field, value, .. } => obj
                .len()
                .saturating_add(field.len())
                .saturating_add(expr_tree_bytes(value, cap - total, depth + 1)),
            Stmt::IndexAssign { obj, index, value, .. } => obj
                .len()
                .saturating_add(expr_tree_bytes(index, cap - total, depth + 1))
                .saturating_add(expr_tree_bytes(value, cap - total, depth + 1)),
            Stmt::DerefAssign { target, value, .. } => expr_tree_bytes(target, cap - total, depth + 1)
                .saturating_add(expr_tree_bytes(value, cap - total, depth + 1)),
            Stmt::For { var, start, end, body, .. } => var
                .len()
                .saturating_add(expr_tree_bytes(start, cap - total, depth + 1))
                .saturating_add(expr_tree_bytes(end, cap - total, depth + 1))
                .saturating_add(stmt_tree_bytes(body, cap - total, depth + 1)),
            Stmt::ForIn { var, var2, iter, body, .. } => var
                .len()
                .saturating_add(var2.as_ref().map_or(0, String::len))
                .saturating_add(expr_tree_bytes(iter, cap - total, depth + 1))
                .saturating_add(stmt_tree_bytes(body, cap - total, depth + 1)),
            Stmt::If { cond, then_body, else_body, .. } => expr_tree_bytes(cond, cap - total, depth + 1)
                .saturating_add(stmt_tree_bytes(then_body, cap - total, depth + 1))
                .saturating_add(stmt_tree_bytes(else_body, cap - total, depth + 1)),
            Stmt::While { cond, invariant, decreases, body, .. } => {
                let mut w = expr_tree_bytes(cond, cap - total, depth + 1)
                    .saturating_add(stmt_tree_bytes(body, cap - total, depth + 1));
                if let Some(e) = invariant {
                    w = w.saturating_add(expr_tree_bytes(e, cap - total, depth + 1));
                }
                if let Some(e) = decreases {
                    w = w.saturating_add(expr_tree_bytes(e, cap - total, depth + 1));
                }
                w
            }
            Stmt::Prove { expr, .. } | Stmt::ExprStmt { expr, .. } => expr_tree_bytes(expr, cap - total, depth + 1),
            Stmt::Loop { body, .. }
            | Stmt::Region { body, .. }
            | Stmt::Defer { body, .. }
            | Stmt::Unsafe { body, .. } => stmt_tree_bytes(body, cap - total, depth + 1),
            Stmt::Match { subject, arms, .. } => {
                let mut m = expr_tree_bytes(subject, cap - total, depth + 1);
                for arm in arms {
                    m = m.saturating_add(stmt_tree_bytes(&arm.body, cap - total, depth + 1));
                    if m >= cap - total {
                        break;
                    }
                }
                m
            }
            Stmt::Return { value: Some(v), .. } => expr_tree_bytes(v, cap - total, depth + 1),
            Stmt::Return { value: None, .. } | Stmt::Break { .. } | Stmt::Continue { .. } => 0,
        };
        total = total.saturating_add(add);
        if total >= cap {
            return cap;
        }
    }
    total
}

fn expr_tree_bytes(expr: &Expr, cap: usize, depth: usize) -> usize {
    if depth > MAX_VALUE_DEPTH {
        return cap;
    }
    let base = VALUE_SLOT_BYTES;
    if base >= cap {
        return cap;
    }
    let rem = cap - base;
    let extra = match expr {
        Expr::Int { .. } | Expr::Float { .. } | Expr::Bool { .. } => 0,
        Expr::F128Lit { raw, .. } => raw.len(),
        Expr::Str { value, .. } => value.len(),
        Expr::Ident { name, .. } => name.len(),
        Expr::Unary { operand, .. } => expr_tree_bytes(operand, rem, depth + 1),
        Expr::Binary { left, right, .. } => expr_tree_bytes(left, rem, depth + 1)
            .saturating_add(expr_tree_bytes(right, rem, depth + 1)),
        Expr::Call { callee, args, .. } => {
            let mut c = callee.len();
            for a in args {
                c = c.saturating_add(expr_tree_bytes(a, rem.saturating_sub(c), depth + 1));
                if c >= rem {
                    break;
                }
            }
            c
        }
        Expr::CallExpr { callee, args, .. } => {
            let mut c = expr_tree_bytes(callee, rem, depth + 1);
            for a in args {
                c = c.saturating_add(expr_tree_bytes(a, rem.saturating_sub(c), depth + 1));
                if c >= rem {
                    break;
                }
            }
            c
        }
        Expr::Field { obj, field, .. } => field.len().saturating_add(expr_tree_bytes(obj, rem, depth + 1)),
        Expr::Index { obj, index, .. } => expr_tree_bytes(obj, rem, depth + 1)
            .saturating_add(expr_tree_bytes(index, rem, depth + 1)),
        Expr::Slice { obj, start, end, .. } => {
            let mut c = expr_tree_bytes(obj, rem, depth + 1);
            if let Some(s) = start {
                c = c.saturating_add(expr_tree_bytes(s, rem.saturating_sub(c), depth + 1));
            }
            if let Some(e) = end {
                c = c.saturating_add(expr_tree_bytes(e, rem.saturating_sub(c), depth + 1));
            }
            c
        }
        Expr::ArrayLit { items, .. } | Expr::TupleLit { items, .. } | Expr::EnumLit { args: items, .. } => {
            let mut c = 0usize;
            for it in items {
                c = c.saturating_add(expr_tree_bytes(it, rem.saturating_sub(c), depth + 1));
                if c >= rem {
                    break;
                }
            }
            c
        }
        Expr::StructLit { name, fields, .. } => {
            let mut c = name.len();
            for (k, v) in fields {
                c = c
                    .saturating_add(k.len())
                    .saturating_add(expr_tree_bytes(v, rem.saturating_sub(c), depth + 1));
                if c >= rem {
                    break;
                }
            }
            c
        }
        Expr::IfExpr { cond, then_branch, else_branch, .. } => expr_tree_bytes(cond, rem, depth + 1)
            .saturating_add(stmt_tree_bytes(then_branch, rem, depth + 1))
            .saturating_add(stmt_tree_bytes(else_branch, rem, depth + 1)),
        Expr::MatchExpr { subject, arms, .. } => {
            let mut c = expr_tree_bytes(subject, rem, depth + 1);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    c = c.saturating_add(expr_tree_bytes(g, rem.saturating_sub(c), depth + 1));
                }
                c = c.saturating_add(stmt_tree_bytes(&arm.body, rem.saturating_sub(c), depth + 1));
                if c >= rem { break; }
            }
            c
        }
        Expr::Closure { params, body, .. } => params
            .len()
            .saturating_mul(MAP_ENTRY_BYTES)
            .saturating_add(stmt_tree_bytes(body, rem, depth + 1)),
        Expr::AddrOf { name, .. } => name.len(),
        Expr::Deref { operand, .. } => expr_tree_bytes(operand, rem, depth + 1),
        Expr::Perform { effect, op, args, .. } => {
            let mut c = effect.len().saturating_add(op.len());
            for a in args {
                c = c.saturating_add(expr_tree_bytes(a, rem.saturating_sub(c), depth + 1));
                if c >= rem {
                    break;
                }
            }
            c
        }
        Expr::Handle { body, arms, .. } => {
            let mut c = stmt_tree_bytes(body, rem, depth + 1);
            for arm in arms {
                c = c.saturating_add(stmt_tree_bytes(&arm.body, rem.saturating_sub(c), depth + 1));
                if c >= rem {
                    break;
                }
            }
            c
        }
    };
    base.saturating_add(extra).min(cap)
}

struct EnvFrame {
    vars: HashMap<String, Value>,
    ref_cells: HashMap<String, usize>,
    owned_cells: Vec<usize>,
    bytes: usize,
}

impl EnvFrame {
    fn empty() -> Self {
        Self {
            vars: HashMap::new(),
            ref_cells: HashMap::new(),
            owned_cells: Vec::new(),
            bytes: 0,
        }
    }
}

#[derive(Debug, Clone)]
struct EffectHandlerFrame {
    arms: Vec<HandleArm>,
    outer_refs: HashMap<String, usize>,
}

fn map_env_bytes(map: &HashMap<String, Value>) -> usize {
    let cap = HEAP_BUDGET.saturating_add(1);
    let mut total = 0usize;
    for (k, v) in map {
        total = total
            .saturating_add(MAP_ENTRY_BYTES)
            .saturating_add(k.len())
            .saturating_add(v.heap_bytes_capped(cap.saturating_sub(total), 1));
        if total >= cap {
            return cap;
        }
    }
    total
}

#[derive(Debug, Clone)]
struct HeapBlock {
    base: i64,
    data: Vec<u8>,
    freed: bool,
    readonly: bool,
    alloc_line: usize,
    free_line: usize,
    island_id: Option<i64>,
}

#[derive(Debug, Clone)]
struct IslandState {
    id: i64,
    frozen: bool,
    refcount: i64,
    dropped: bool,
    bytes_used: usize,
    meta_bytes: usize,
    blocks: Vec<usize>,
}

#[derive(Debug, Clone)]
struct CslabState {
    obj_size: usize,
    meta_bytes: usize,
    slots: Vec<Option<usize>>, // heap slot index
    pins: Vec<u32>,
    freed: bool,
}

#[derive(Debug, Clone)]
pub struct VmTrap {
    pub exit_code: i32,
    pub code: &'static str,
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct VmStats {
    pub steps: u64,
    pub allocs: u64,
    pub frees: u64,
    pub live_blocks: usize,
    pub island_bytes: usize,
}

#[derive(Debug, Clone)]
pub struct SmtWitness {
    pub kind: &'static str,
    pub line: usize,
    pub counterexample: i64,
    pub bound: i64,
    pub known_facts: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct VmOutcome {
    pub exit_code: i32,
    pub return_value: i64,
    pub stdout: String,
    pub trap: Option<VmTrap>,
    pub smt_witness: Option<SmtWitness>,
    pub stats: VmStats,
}

enum Flow {
    None,
    Return(Value),
    Break,
    Continue,
}

type DeferEntry = (Vec<Stmt>, usize);
type OwnedEntry = (String, usize, usize);
type TailCallArgs = (Vec<Value>, Vec<usize>, usize);

pub struct SandboxVm<'a> {
    functions: HashMap<String, &'a FnDecl>,
    externs: HashSet<String>,
    consts: HashMap<String, Value>,
    consts_bytes: usize,
    heap: Vec<HeapBlock>,
    islands: HashMap<i64, IslandState>,
    cslabs: HashMap<i64, CslabState>,
    next_island_id: i64,
    next_cslab_id: i64,
    live_bytes: usize,
    max_steps: u64,
    steps: u64,
    allocs: u64,
    frees: u64,
    island_bytes_total: usize,
    call_depth: usize,
    stdout: String,
    v55: V55State,
    smt_witness: Option<SmtWitness>,
    ref_cells: Vec<Value>,
    invalid_cells: HashSet<usize>,
    effect_handlers: Vec<EffectHandlerFrame>,
    resume_slots: Vec<Option<Value>>,
    abort_value: Option<Value>,
}

impl<'a> SandboxVm<'a> {
    pub fn new(prog: &'a Program, max_steps: u64) -> Self {
        let mut functions = HashMap::new();
        for f in &prog.functions {
            functions.insert(f.name.clone(), f);
        }
        let externs = prog.extern_fns.iter().cloned().collect();
        Self {
            functions,
            externs,
            consts: HashMap::new(),
            consts_bytes: 0,
            heap: Vec::new(),
            islands: HashMap::new(),
            cslabs: HashMap::new(),
            next_island_id: 1,
            next_cslab_id: 1,
            live_bytes: 0,
            max_steps: max_steps.clamp(1_000, MAX_ALLOWED_STEPS),
            steps: 0,
            allocs: 0,
            frees: 0,
            island_bytes_total: 0,
            call_depth: 0,
            stdout: String::new(),
            v55: V55State::new(),
            smt_witness: None,
            ref_cells: Vec::new(),
            invalid_cells: HashSet::new(),
            effect_handlers: Vec::new(),
            resume_slots: Vec::new(),
            abort_value: None,
        }
    }

    pub fn run(mut self, prog: &'a Program, leak_fail: bool) -> VmOutcome {
        // 최상위 상수 평가 및 예산 회계 반영
        let mut empty_env = EnvFrame::empty();
        for c in &prog.consts {
            match self.eval_expr(&c.value, &mut empty_env) {
                Ok(v) => {
                    let b = MAP_ENTRY_BYTES
                        .saturating_add(c.name.len())
                        .saturating_add(v.heap_bytes());
                    if let Err(t) = self.reserve_mem(b, c.span.line) {
                        return self.finish(0, Some(t));
                    }
                    self.consts_bytes = self.consts_bytes.saturating_add(b);
                    self.consts.insert(c.name.clone(), v);
                }
                Err(t) => return self.finish(0, Some(t)),
            }
        }

        if !self.functions.contains_key("main") {
            return self.finish(
                0,
                Some(VmTrap {
                    exit_code: 1,
                    code: "E_VM_NO_MAIN",
                    line: 1,
                    message: "진입점 함수 `pub fn main()`을 찾을 수 없습니다.".to_string(),
                }),
            );
        }

        match self.call_function("main", Vec::new(), Vec::new(), 0, 1) {
            Ok(ret) => {
                let leak_info = if leak_fail {
                    let live_plain: Vec<(usize, usize)> = self
                        .heap
                        .iter()
                        .filter(|b| !b.freed && !b.readonly && b.island_id.is_none())
                        .map(|b| (b.alloc_line, b.data.len()))
                        .collect();
                    if let Some(&(first_line, first_len)) = live_plain.first() {
                        Some((live_plain.len(), first_line, first_len))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some((cnt, first_line, first_len)) = leak_info {
                    return self.finish(
                        ret.as_i64(),
                        Some(VmTrap {
                            exit_code: TRAP_LEAK,
                            code: "E_VM_LEAK",
                            line: first_line,
                            message: format!(
                                "메모리 누수 감지(--leak-fail): 미해제 힙 블록 {}개 잔존 (최초 할당: {}행, {}B)",
                                cnt, first_line, first_len
                            ),
                        }),
                    );
                }
                self.finish(ret.as_i64(), None)
            }
            Err(trap) => self.finish(0, Some(trap)),
        }
    }

    fn finish(self, return_value: i64, trap: Option<VmTrap>) -> VmOutcome {
        let live_blocks = self.heap.iter().filter(|b| !b.freed).count();
        let exit_code = match &trap {
            Some(t) => t.exit_code,
            None => 0,
        };
        VmOutcome {
            exit_code,
            return_value,
            stdout: self.stdout,
            trap,
            smt_witness: self.smt_witness,
            stats: VmStats {
                steps: self.steps,
                allocs: self.allocs,
                frees: self.frees,
                live_blocks,
                island_bytes: self.island_bytes_total,
            },
        }
    }

    fn oom_trap(&self, line: usize) -> VmTrap {
        VmTrap {
            exit_code: TRAP_OOM,
            code: "E_VM_OOM",
            line,
            message: format!(
                "샌드박스 메모리 예산({} MB)을 초과했습니다.",
                HEAP_BUDGET / (1024 * 1024)
            ),
        }
    }

    fn check_mem_available(&self, additional: usize, line: usize) -> Result<(), VmTrap> {
        match self.live_bytes.checked_add(additional) {
            Some(n) if n <= HEAP_BUDGET => Ok(()),
            _ => Err(self.oom_trap(line)),
        }
    }

    fn reserve_mem(&mut self, bytes: usize, line: usize) -> Result<(), VmTrap> {
        let next = self
            .live_bytes
            .checked_add(bytes)
            .filter(|&n| n <= HEAP_BUDGET)
            .ok_or_else(|| self.oom_trap(line))?;
        self.live_bytes = next;
        Ok(())
    }

    fn release_mem(&mut self, bytes: usize) {
        self.live_bytes = self.live_bytes.saturating_sub(bytes);
    }

    fn promote_var_cell(&mut self, env: &mut EnvFrame, name: &str, line: usize) -> Result<usize, VmTrap> {
        self.promote_var_cell_mode(env, name, true, line)
    }

    fn promote_var_cell_mode(
        &mut self,
        env: &mut EnvFrame,
        name: &str,
        own_in_frame: bool,
        line: usize,
    ) -> Result<usize, VmTrap> {
        if let Some(&cid) = env.ref_cells.get(name) {
            return Ok(cid);
        }
        let val = env
            .vars
            .get(name)
            .cloned()
            .or_else(|| self.consts.get(name).cloned())
            .ok_or_else(|| VmTrap {
                exit_code: 1,
                code: "E_VM_UNKNOWN_VAR",
                line,
                message: format!("참조를 생성할 변수 `{}`를 찾을 수 없습니다.", name),
            })?;
        let cid = self.ref_cells.len();
        self.ref_cells.push(val);
        env.ref_cells.insert(name.to_string(), cid);
        if own_in_frame {
            env.owned_cells.push(cid);
        }
        Ok(cid)
    }

    fn env_get_val<'v>(&'v self, env: &'v EnvFrame, name: &str) -> Option<&'v Value> {
        if let Some(&cid) = env.ref_cells.get(name) {
            if let Some(v) = self.ref_cells.get(cid) {
                return Some(v);
            }
        }
        env.vars.get(name)
    }

    fn deref_if_ref<'v>(&'v self, v: &'v Value) -> &'v Value {
        if let Value::Ref(cid) = v {
            if let Some(inner) = self.ref_cells.get(*cid) {
                return inner;
            }
        }
        v
    }

    fn invalidate_env_cells(&mut self, env: &EnvFrame) {
        for &cid in &env.owned_cells {
            self.invalid_cells.insert(cid);
        }
    }

    fn env_set(
        &mut self,
        env: &mut EnvFrame,
        name: String,
        val: Value,
        line: usize,
    ) -> Result<(), VmTrap> {
        if let Some(&cid) = env.ref_cells.get(&name) {
            if let Some(cell) = self.ref_cells.get_mut(cid) {
                *cell = val.clone();
            }
        }
        let new_val_b = val.heap_bytes();
        if new_val_b > HEAP_BUDGET {
            return Err(self.oom_trap(line));
        }
        let (old_b, entry_extra) = match env.vars.get(&name) {
            Some(old) => (old.heap_bytes(), 0usize),
            None => (0usize, MAP_ENTRY_BYTES.saturating_add(name.len())),
        };
        let new_b = new_val_b.saturating_add(entry_extra);
        if new_b > old_b {
            let delta = new_b - old_b;
            self.reserve_mem(delta, line)?;
            env.bytes = env.bytes.saturating_add(delta);
        } else if old_b > new_b {
            let delta = old_b - new_b;
            self.release_mem(delta);
            env.bytes = env.bytes.saturating_sub(delta);
        }
        env.vars.insert(name, val);
        Ok(())
    }

    fn tick(&mut self, line: usize) -> Result<(), VmTrap> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(VmTrap {
                exit_code: TRAP_MAX_STEPS,
                code: "E_VM_MAX_STEPS",
                line,
                message: format!(
                    "샌드박스 최대 스텝 한도({} 스텝)를 초과했습니다. 무한 루프를 확인하세요.",
                    self.max_steps
                ),
            });
        }
        Ok(())
    }

    fn push_stdout(&mut self, text: &str) {
        if self.stdout.len() < MAX_STDOUT_BYTES {
            let remaining = MAX_STDOUT_BYTES - self.stdout.len();
            if text.len() <= remaining {
                self.stdout.push_str(text);
            } else {
                let mut end = remaining;
                while end > 0 && !text.is_char_boundary(end) {
                    end -= 1;
                }
                self.stdout.push_str(&text[..end]);
                self.stdout.push_str("\n...[출력 상한 64KB 도달]");
            }
        }
    }

    fn heap_alloc(&mut self, size: usize, line: usize, island_id: Option<i64>) -> Result<i64, VmTrap> {
        let alloc_sz = size.max(MIN_HEAP_BLOCK_BYTES);
        let stride_usize = usize::try_from(HEAP_SLOT_STRIDE).unwrap_or(usize::MAX);
        if alloc_sz >= stride_usize {
            return Err(VmTrap {
                exit_code: TRAP_OOM,
                code: "E_VM_OOM",
                line,
                message: "단일 블록 최대 할당 크기(1 MB)를 초과했습니다.".to_string(),
            });
        }
        if self.heap.len() >= MAX_ALLOC_SLOTS {
            return Err(self.oom_trap(line));
        }
        self.reserve_mem(alloc_sz, line)?;
        let slot_idx = self.heap.len();
        let slot_i64 = i64::try_from(slot_idx).map_err(|_| self.oom_trap(line))?;
        let base = slot_i64
            .checked_mul(HEAP_SLOT_STRIDE)
            .and_then(|off| HEAP_BASE_ADDR.checked_add(off))
            .ok_or_else(|| self.oom_trap(line))?;
        self.heap.push(HeapBlock {
            base,
            data: vec![0u8; alloc_sz],
            freed: false,
            readonly: false,
            alloc_line: line,
            free_line: 0,
            island_id,
        });
        self.allocs += 1;
        Ok(base)
    }

    fn checked_scaled_offset(&self, index: i64, scale: i64, line: usize) -> Result<i64, VmTrap> {
        index.checked_mul(scale).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!(
                "인덱스 오프셋 계산 오버플로가 감지되었습니다 (index={}, stride={}).",
                index, scale
            ),
        })
    }

    /// 베이스 주소와 실효 주소가 반드시 동일 슬롯에 속하도록 강제하고,
    /// 오버플로·wasm32 32비트 랩어라운드·UAF·동결 아일랜드 쓰기·경계 초과를 검증한다.
    fn resolve_slot(
        &self,
        addr: i64,
        byte_off: i64,
        width: usize,
        writable: bool,
        line: usize,
    ) -> Result<(usize, usize), VmTrap> {
        let base_rel = addr.checked_sub(HEAP_BASE_ADDR).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!("유효하지 않은 베이스 포인터 주소(0x{:X}) 접근이 차단되었습니다.", addr),
        })?;
        if base_rel < 0 {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!("유효하지 않은 베이스 포인터 주소(0x{:X}) 접근이 차단되었습니다.", addr),
            });
        }
        let eff_addr = addr.checked_add(byte_off).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!(
                "포인터 오프셋 연산 오버플로가 감지되었습니다 (base=0x{:X}, offset={}).",
                addr, byte_off
            ),
        })?;
        let eff_rel = eff_addr.checked_sub(HEAP_BASE_ADDR).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!("유효하지 않은 실효 포인터 주소(0x{:X}) 접근이 차단되었습니다.", eff_addr),
        })?;
        if eff_rel < 0 {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!("유효하지 않은 실효 포인터 주소(0x{:X}) 접근이 차단되었습니다.", eff_addr),
            });
        }
        let base_slot_i64 = base_rel / HEAP_SLOT_STRIDE;
        let eff_slot_i64 = eff_rel / HEAP_SLOT_STRIDE;
        if base_slot_i64 != eff_slot_i64 {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!(
                    "슬롯 경계 교차 접근 차단: 베이스 슬롯({})과 실효 슬롯({})이 일치하지 않습니다.",
                    base_slot_i64, eff_slot_i64
                ),
            });
        }
        if u32::try_from(base_slot_i64).is_err() {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!("힙 슬롯 인덱스({})가 32비트 안전 범위를 초과했습니다.", base_slot_i64),
            });
        }
        let slot_idx = usize::try_from(base_slot_i64).map_err(|_| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!("힙 슬롯 인덱스({}) 변환에 실패했습니다.", base_slot_i64),
        })?;
        let inner_off_i64 = eff_rel % HEAP_SLOT_STRIDE;
        let inner_off = usize::try_from(inner_off_i64).map_err(|_| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!("슬롯 내부 오프셋({}) 변환에 실패했습니다.", inner_off_i64),
        })?;

        let block = self.heap.get(slot_idx).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!("등록되지 않은 힙 주소(0x{:X}) 접근입니다.", eff_addr),
        })?;
        if block.freed {
            return Err(VmTrap {
                exit_code: TRAP_UAF,
                code: "E_VM_UAF",
                line,
                message: format!(
                    "Use-After-Free 감지: {}행에서 할당되고 {}행에서 이미 해제된 메모리에 접근했습니다.",
                    block.alloc_line, block.free_line
                ),
            });
        }
        if writable {
            if block.readonly {
                return Err(VmTrap {
                    exit_code: TRAP_RO_WRITE,
                    code: "E_VM_RO_WRITE",
                    line,
                    message: "`mem_freeze_ro` 또는 `const_table`로 동결된 읽기 전용 메모리 영역에 쓸 수 없습니다.".to_string(),
                });
            }
            if let Some(isl_id) = block.island_id {
                if let Some(isl) = self.islands.get(&isl_id) {
                    if isl.frozen {
                        return Err(VmTrap {
                            exit_code: TRAP_FROZEN_WRITE,
                            code: "E_VM_FROZEN_WRITE",
                            line,
                            message: format!(
                                "동결(Frozen)된 아일랜드(#{}) 메모리에 대한 쓰기 연산이 거부되었습니다.",
                                isl_id
                            ),
                        });
                    }
                }
            }
        }
        let end_off = inner_off.checked_add(width).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: "버퍼 접근 범위 계산 중 오버플로가 발생했습니다.".to_string(),
        })?;
        if end_off > block.data.len() {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!(
                    "버퍼 경계 초과(OOB): 할당 크기 {}B, 접근 범위 [{}..{})",
                    block.data.len(),
                    inner_off,
                    end_off
                ),
            });
        }
        Ok((slot_idx, inner_off))
    }

    fn heap_free_ptr(&mut self, addr: i64, line: usize) -> Result<(), VmTrap> {
        if addr == 0 {
            return Ok(());
        }
        let rel = addr.checked_sub(HEAP_BASE_ADDR).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: format!("유효하지 않은 힙 베이스 포인터(0x{:X}) 해제 시도입니다.", addr),
        })?;
        if rel < 0 || rel % HEAP_SLOT_STRIDE != 0 {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!("유효하지 않은 힙 베이스 포인터(0x{:X}) 해제 시도입니다.", addr),
            });
        }
        let slot_i64 = rel / HEAP_SLOT_STRIDE;
        if u32::try_from(slot_i64).is_err() {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: "존재하지 않는 힙 슬롯 해제 시도입니다.".to_string(),
            });
        }
        let slot_idx = usize::try_from(slot_i64).map_err(|_| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: "존재하지 않는 힙 슬롯 해제 시도입니다.".to_string(),
        })?;
        let island_id = self
            .heap
            .get(slot_idx)
            .ok_or_else(|| VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: "존재하지 않는 힙 슬롯 해제 시도입니다.".to_string(),
            })?
            .island_id;
        if let Some(isl_id) = island_id {
            if let Some(isl) = self.islands.get(&isl_id) {
                if isl.frozen {
                    return Err(VmTrap {
                        exit_code: TRAP_FROZEN_WRITE,
                        code: "E_VM_FROZEN_WRITE",
                        line,
                        message: format!(
                            "동결(Frozen)된 아일랜드(#{}) 블록은 `mem_free`로 직접 해제할 수 없습니다.",
                            isl_id
                        ),
                    });
                }
            }
        }
        let block = self.heap.get_mut(slot_idx).ok_or_else(|| VmTrap {
            exit_code: TRAP_OOB,
            code: "E_VM_OOB",
            line,
            message: "존재하지 않는 힙 슬롯 해제 시도입니다.".to_string(),
        })?;
        if block.freed {
            return Err(VmTrap {
                exit_code: TRAP_DOUBLE_FREE,
                code: "E_VM_DOUBLE_FREE",
                line,
                message: format!(
                    "Double-Free 감지: {}행에서 할당되고 {}행에서 이미 해제된 포인터를 다시 해제했습니다.",
                    block.alloc_line, block.free_line
                ),
            });
        }
        if block.readonly {
            return Err(VmTrap {
                exit_code: TRAP_RO_WRITE,
                code: "E_VM_RO_WRITE",
                line,
                message: "읽기 전용(`mem_freeze_ro`/`const_table`) 메모리 블록은 `mem_free`로 해제할 수 없습니다.".to_string(),
            });
        }
        let freed_len = block.data.len();
        block.data = Vec::new();
        block.freed = true;
        block.free_line = line;
        self.release_mem(freed_len);
        self.frees += 1;
        Ok(())
    }

    /// 스코프 종료 시 `defer`(LIFO) 및 `let own` RAII 해제를 누락 없이 실행한다.
    fn run_scope_cleanup(
        &mut self,
        env: &mut EnvFrame,
        defers: Vec<DeferEntry>,
        owned_ptrs: Vec<OwnedEntry>,
    ) -> Result<(), VmTrap> {
        let mut defer_err: Option<VmTrap> = None;
        for (d, d_bytes) in defers.into_iter().rev() {
            self.release_mem(d_bytes);
            if defer_err.is_none() {
                let mut inner_defers = Vec::new();
                let mut inner_owned = Vec::new();
                let exec_res = self.exec_block(&d, env, &mut inner_defers, &mut inner_owned);
                let nested_res = self.run_scope_cleanup(env, inner_defers, inner_owned);
                if let Err(t) = exec_res {
                    defer_err = Some(t);
                } else if let Err(t) = nested_res {
                    defer_err = Some(t);
                }
            }
        }
        for (oname, oline, o_bytes) in owned_ptrs.into_iter().rev() {
            self.release_mem(o_bytes);
            if let Some(Value::Int(ptr)) = env.vars.get(&oname).cloned() {
                if ptr >= HEAP_BASE_ADDR {
                    let _ = self.heap_free_ptr(ptr, oline);
                }
            }
        }
        if let Some(t) = defer_err {
            return Err(t);
        }
        Ok(())
    }

    fn eval_args(
        &mut self,
        args: &[Expr],
        env: &mut EnvFrame,
        line: usize,
    ) -> Result<TailCallArgs, VmTrap> {
        let mut evaluated = Vec::with_capacity(args.len());
        let mut per_arg_bytes = Vec::with_capacity(args.len());
        let mut total_bytes = 0usize;
        for a in args {
            let v = match self.eval_expr(a, env) {
                Ok(v) => v,
                Err(t) => {
                    self.release_mem(total_bytes);
                    return Err(t);
                }
            };
            let vb = v.heap_bytes();
            if let Err(t) = self.reserve_mem(vb, line) {
                self.release_mem(total_bytes);
                return Err(t);
            }
            total_bytes = total_bytes.saturating_add(vb);
            per_arg_bytes.push(vb);
            evaluated.push(v);
        }
        Ok((evaluated, per_arg_bytes, total_bytes))
    }

    fn call_function(
        &mut self,
        name: &str,
        mut args: Vec<Value>,
        mut arg_bytes: Vec<usize>,
        mut total_arg_bytes: usize,
        call_line: usize,
    ) -> Result<Value, VmTrap> {
        if self.call_depth >= MAX_CALL_DEPTH {
            self.release_mem(total_arg_bytes);
            return Err(VmTrap {
                exit_code: TRAP_STACK_OVERFLOW,
                code: "E_VM_STACK_OVERFLOW",
                line: call_line,
                message: format!("호출 스택 깊이 한도({})를 초과했습니다.", MAX_CALL_DEPTH),
            });
        }
        let func = match self.functions.get(name) {
            Some(&f) => f,
            None => {
                self.release_mem(total_arg_bytes);
                return Err(VmTrap {
                    exit_code: 1,
                    code: "E_VM_UNKNOWN_FN",
                    line: call_line,
                    message: format!("정의되지 않은 함수 `{}` 호출입니다.", name),
                });
            }
        };

        self.call_depth += 1;

        // O(1) self-tail-call optimization loop
        let final_result = loop {
            if let Err(t) = self.tick(func.span.line) {
                self.release_mem(total_arg_bytes);
                break Err(t);
            }
            if let Err(t) = self.reserve_mem(self.consts_bytes, func.span.line) {
                self.release_mem(total_arg_bytes);
                break Err(t);
            }
            let mut env = EnvFrame {
                vars: self.consts.clone(),
                ref_cells: HashMap::new(),
                owned_cells: Vec::new(),
                bytes: self.consts_bytes,
            };

            let mut arg_iter = args.into_iter().zip(arg_bytes);
            let mut remaining_arg_bytes = total_arg_bytes;
            let mut bind_err: Option<VmTrap> = None;
            for param in &func.params {
                let (val, vb) = arg_iter.next().unwrap_or((Value::Int(0), 0));
                if vb > 0 {
                    self.release_mem(vb);
                    remaining_arg_bytes = remaining_arg_bytes.saturating_sub(vb);
                }
                if let Err(t) = self.env_set(&mut env, param.name.clone(), val, func.span.line) {
                    bind_err = Some(t);
                    break;
                }
            }
            drop(arg_iter);
            if remaining_arg_bytes > 0 {
                self.release_mem(remaining_arg_bytes);
            }
            if let Some(t) = bind_err {
                self.release_mem(env.bytes);
                break Err(t);
            }

            // Runtime `requires` contract check
            let mut req_err: Option<VmTrap> = None;
            for req in &func.requires {
                match self.eval_expr(req, &mut env) {
                    Ok(v) if v.as_bool() => {}
                    Ok(_) => {
                        self.record_witness("requires", req, &mut env);
                        req_err = Some(VmTrap {
                            exit_code: TRAP_CONTRACT,
                            code: "E_VM_CONTRACT_REQ",
                            line: req.span().line,
                            message: format!("함수 `{}`의 `requires` 사전조건 계약이 위반되었습니다.", func.name),
                        });
                        break;
                    }
                    Err(t) => {
                        req_err = Some(t);
                        break;
                    }
                }
            }
            if let Some(t) = req_err {
                self.invalidate_env_cells(&env);
                self.release_mem(env.bytes);
                break Err(t);
            }

            let mut defers: Vec<DeferEntry> = Vec::new();
            let mut owned_ptrs: Vec<OwnedEntry> = Vec::new();
            let mut tail_next: Option<TailCallArgs> = None;
            let mut ret_val = Value::Int(0);

            let exec_res = self.exec_block_with_tco(
                &func.body,
                &func.name,
                &mut env,
                &mut defers,
                &mut owned_ptrs,
                &mut tail_next,
            );
            let cleanup_res = self.run_scope_cleanup(&mut env, defers, owned_ptrs);

            match exec_res {
                Ok(Flow::Return(v)) => ret_val = v,
                Ok(_) => {}
                Err(t) => {
                    if let Some((_, _, tb)) = tail_next {
                        self.release_mem(tb);
                    }
                    self.invalidate_env_cells(&env);
                    self.release_mem(env.bytes);
                    break Err(t);
                }
            }
            if let Err(t) = cleanup_res {
                if let Some((_, _, tb)) = tail_next {
                    self.release_mem(tb);
                }
                self.invalidate_env_cells(&env);
                self.release_mem(env.bytes);
                break Err(t);
            }

            if let Some((next_args, next_arg_bytes, next_total_bytes)) = tail_next {
                self.invalidate_env_cells(&env);
                self.release_mem(env.bytes);
                args = next_args;
                arg_bytes = next_arg_bytes;
                total_arg_bytes = next_total_bytes;
                continue;
            }

            // Runtime `ensures` contract check (`result` bound to return value)
            if !func.ensures.is_empty() {
                if let Err(t) = self.env_set(&mut env, "result".to_string(), ret_val.clone(), func.span.line) {
                    self.invalidate_env_cells(&env);
                    self.release_mem(env.bytes);
                    break Err(t);
                }
                let mut ens_err: Option<VmTrap> = None;
                for ens in &func.ensures {
                    match self.eval_expr(ens, &mut env) {
                        Ok(v) if v.as_bool() => {}
                        Ok(_) => {
                            self.record_witness("ensures", ens, &mut env);
                            ens_err = Some(VmTrap {
                                exit_code: TRAP_CONTRACT,
                                code: "E_VM_CONTRACT_ENS",
                                line: ens.span().line,
                                message: format!("함수 `{}`의 `ensures` 사후조건 계약이 위반되었습니다.", func.name),
                            });
                            break;
                        }
                        Err(t) => {
                            ens_err = Some(t);
                            break;
                        }
                    }
                }
                if let Some(t) = ens_err {
                    self.invalidate_env_cells(&env);
                    self.release_mem(env.bytes);
                    break Err(t);
                }
            }

            self.invalidate_env_cells(&env);
            self.release_mem(env.bytes);
            break Ok(ret_val);
        };

        self.call_depth -= 1;
        final_result
    }

    fn exec_block_with_tco(
        &mut self,
        stmts: &[Stmt],
        self_fn: &str,
        env: &mut EnvFrame,
        defers: &mut Vec<DeferEntry>,
        owned_ptrs: &mut Vec<OwnedEntry>,
        tail_next: &mut Option<TailCallArgs>,
    ) -> Result<Flow, VmTrap> {
        for stmt in stmts {
            // Check direct tail recursion: `return self_fn(a, b, ...);`
            if defers.is_empty() && owned_ptrs.is_empty() {
                if let Stmt::Return { value: Some(Expr::Call { callee, args, span }), .. } = stmt {
                    if callee == self_fn {
                        let evaluated = self.eval_args(args, env, span.line)?;
                        *tail_next = Some(evaluated);
                        return Ok(Flow::Return(Value::Int(0)));
                    }
                }
            }
            let flow = self.exec_stmt(stmt, env, defers, owned_ptrs)?;
            if !matches!(flow, Flow::None) {
                return Ok(flow);
            }
        }
        Ok(Flow::None)
    }

    fn exec_block(
        &mut self,
        stmts: &[Stmt],
        env: &mut EnvFrame,
        defers: &mut Vec<DeferEntry>,
        owned_ptrs: &mut Vec<OwnedEntry>,
    ) -> Result<Flow, VmTrap> {
        for stmt in stmts {
            let flow = self.exec_stmt(stmt, env, defers, owned_ptrs)?;
            if !matches!(flow, Flow::None) {
                return Ok(flow);
            }
        }
        Ok(Flow::None)
    }

    fn exec_stmt(
        &mut self,
        stmt: &Stmt,
        env: &mut EnvFrame,
        defers: &mut Vec<DeferEntry>,
        owned_ptrs: &mut Vec<OwnedEntry>,
    ) -> Result<Flow, VmTrap> {
        match stmt {
            Stmt::Let { name, owned, value, span, .. } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                self.env_set(env, name.clone(), val, span.line)?;
                if *owned {
                    let ob = OWNED_ENTRY_BYTES.saturating_add(name.len());
                    self.reserve_mem(ob, span.line)?;
                    owned_ptrs.push((name.clone(), span.line, ob));
                }
                Ok(Flow::None)
            }
            Stmt::LetTuple { names, value, span } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                let elems = match val {
                    Value::Tuple(items) | Value::Array(items) => items,
                    other => vec![other],
                };
                for (idx, (n, _)) in names.iter().enumerate() {
                    if n == "_" { continue; }
                    let v = elems.get(idx).cloned().unwrap_or(Value::Int(0));
                    self.env_set(env, n.clone(), v, span.line)?;
                }
                Ok(Flow::None)
            }
            Stmt::Assign { name, value, span } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                self.env_set(env, name.clone(), val, span.line)?;
                Ok(Flow::None)
            }
            Stmt::FieldAssign { obj, field, value, span } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                let new_val_b = val.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 1);
                if new_val_b > HEAP_BUDGET {
                    return Err(self.oom_trap(span.line));
                }
                let target_cid = match env.ref_cells.get(obj).copied() {
                    Some(cid) => match self.ref_cells.get(cid) {
                        Some(Value::Ref(inner)) => Some(*inner),
                        _ => Some(cid),
                    },
                    None => match env.vars.get(obj) {
                        Some(Value::Ref(cid)) => Some(*cid),
                        _ => None,
                    },
                };
                if let Some(cid) = target_cid {
                    if self.invalid_cells.contains(&cid) {
                        return Err(VmTrap {
                            exit_code: TRAP_UAF,
                            code: "E_VM_UAF",
                            line: span.line,
                            message: "이미 종료된 스택 프레임의 참조 필드에 쓸 수 없습니다.".to_string(),
                        });
                    }
                    let mut updated = None;
                    if let Some(cell) = self.ref_cells.get_mut(cid) {
                        match cell {
                            Value::Struct { fields, .. } => {
                                fields.insert(field.clone(), val.clone());
                                updated = Some(cell.clone());
                            }
                            Value::Tuple(items) => {
                                if let Ok(idx) = field.parse::<usize>() {
                                    if idx < items.len() {
                                        items[idx] = val.clone();
                                        updated = Some(cell.clone());
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(u) = updated {
                        if env.ref_cells.get(obj).copied() == Some(cid) {
                            env.vars.insert(obj.clone(), u);
                        }
                    }
                    return Ok(Flow::None);
                }
                let field_delta = match env.vars.get(obj) {
                    Some(Value::Struct { fields, .. }) => {
                        let (old_b, extra) = match fields.get(field) {
                            Some(old) => (old.heap_bytes(), 0usize),
                            None => (0usize, MAP_ENTRY_BYTES.saturating_add(field.len())),
                        };
                        Some((old_b, new_val_b.saturating_add(extra)))
                    }
                    Some(Value::Tuple(items)) => field.parse::<usize>().ok().and_then(|idx| {
                        items.get(idx).map(|old| (old.heap_bytes(), new_val_b))
                    }),
                    _ => None,
                };
                if let Some((old_b, new_b)) = field_delta {
                    if new_b > old_b {
                        let delta = new_b - old_b;
                        self.reserve_mem(delta, span.line)?;
                        env.bytes = env.bytes.saturating_add(delta);
                    } else if old_b > new_b {
                        let delta = old_b - new_b;
                        self.release_mem(delta);
                        env.bytes = env.bytes.saturating_sub(delta);
                    }
                    match env.vars.get_mut(obj) {
                        Some(Value::Struct { fields, .. }) => {
                            fields.insert(field.clone(), val);
                        }
                        Some(Value::Tuple(items)) => {
                            if let Ok(idx) = field.parse::<usize>() {
                                if idx < items.len() {
                                    items[idx] = val;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Flow::None)
            }
            Stmt::IndexAssign { obj, index, value, span } => {
                self.tick(span.line)?;
                let idx = self.eval_expr(index, env)?.as_i64();
                let val = self.eval_expr(value, env)?;
                let new_val_b = val.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 1);
                if new_val_b > HEAP_BUDGET {
                    return Err(self.oom_trap(span.line));
                }
                let target_cid = match env.ref_cells.get(obj).copied() {
                    Some(cid) => match self.ref_cells.get(cid) {
                        Some(Value::Ref(inner)) => Some(*inner),
                        _ => Some(cid),
                    },
                    None => match env.vars.get(obj) {
                        Some(Value::Ref(cid)) => Some(*cid),
                        _ => None,
                    },
                };
                if let Some(cid) = target_cid {
                    if let Some(Value::Array(arr)) = self.ref_cells.get_mut(cid) {
                        let len = arr.len();
                        let u = usize::try_from(idx).ok().filter(|&u| u < len).ok_or_else(|| VmTrap {
                            exit_code: TRAP_OOB,
                            code: "E_VM_OOB",
                            line: span.line,
                            message: format!("배열 인덱스 범위 초과: index={}, len={}", idx, len),
                        })?;
                        arr[u] = val;
                        let cloned = self.ref_cells[cid].clone();
                        if env.ref_cells.get(obj).copied() == Some(cid) {
                            env.vars.insert(obj.clone(), cloned);
                        }
                        return Ok(Flow::None);
                    }
                }
                let arr_len = match env.vars.get(obj) {
                    Some(Value::Array(arr)) => Some(arr.len()),
                    _ => None,
                };
                if let Some(len) = arr_len {
                    let u = usize::try_from(idx).ok().filter(|&u| u < len).ok_or_else(|| VmTrap {
                        exit_code: TRAP_OOB,
                        code: "E_VM_OOB",
                        line: span.line,
                        message: format!("배열 인덱스 범위 초과: index={}, len={}", idx, len),
                    })?;
                    let old_val_b = match env.vars.get(obj) {
                        Some(Value::Array(arr)) => arr[u].heap_bytes(),
                        _ => 0,
                    };
                    if new_val_b > old_val_b {
                        let delta = new_val_b - old_val_b;
                        self.reserve_mem(delta, span.line)?;
                        env.bytes = env.bytes.saturating_add(delta);
                    } else if old_val_b > new_val_b {
                        let delta = old_val_b - new_val_b;
                        self.release_mem(delta);
                        env.bytes = env.bytes.saturating_sub(delta);
                    }
                    if let Some(Value::Array(arr)) = env.vars.get_mut(obj) {
                        arr[u] = val;
                    }
                } else if let Some(&Value::Int(ptr)) = self.env_get_val(env, obj) {
                    let byte_off = self.checked_scaled_offset(idx, 8, span.line)?;
                    let (slot, off) = self.resolve_slot(ptr, byte_off, 8, true, span.line)?;
                    self.heap[slot].data[off..off + 8].copy_from_slice(&val.as_i64().to_le_bytes());
                }
                Ok(Flow::None)
            }
            Stmt::DerefAssign { target, value, span } => {
                self.tick(span.line)?;
                let tv = self.eval_expr(target, env)?;
                let val = self.eval_expr(value, env)?;
                match tv {
                    Value::Ref(cid) => {
                        if self.invalid_cells.contains(&cid) {
                            return Err(VmTrap {
                                exit_code: TRAP_UAF,
                                code: "E_VM_UAF",
                                line: span.line,
                                message: "이미 종료된 스택 프레임의 참조에 쓸 수 없습니다 (Dangling Ref).".to_string(),
                            });
                        }
                        if let Some(cell) = self.ref_cells.get_mut(cid) {
                            *cell = val;
                        }
                    }
                    Value::Int(ptr) => {
                        let (slot, off) = self.resolve_slot(ptr, 0, 8, true, span.line)?;
                        self.heap[slot].data[off..off + 8].copy_from_slice(&val.as_i64().to_le_bytes());
                    }
                    _ => {
                        return Err(VmTrap {
                            exit_code: TRAP_OOB,
                            code: "E_VM_OOB",
                            line: span.line,
                            message: "유효하지 않은 역참조 쓰기 대상입니다.".to_string(),
                        });
                    }
                }
                Ok(Flow::None)
            }
            Stmt::For { var, start, end, inclusive, body, span } => {
                let sv = self.eval_expr(start, env)?.as_i64();
                let ev = self.eval_expr(end, env)?.as_i64();
                let mut cur = sv;
                loop {
                    self.tick(span.line)?;
                    let cond = if *inclusive { cur <= ev } else { cur < ev };
                    if !cond {
                        break;
                    }
                    self.env_set(env, var.clone(), Value::Int(cur), span.line)?;
                    let mut blk_defers = Vec::new();
                    let mut blk_owned = Vec::new();
                    let res = self.exec_block(body, env, &mut blk_defers, &mut blk_owned);
                    let cln = self.run_scope_cleanup(env, blk_defers, blk_owned);
                    let flow = res?;
                    cln?;
                    match flow {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                    if cur == i64::MAX {
                        break;
                    }
                    cur += 1;
                }
                Ok(Flow::None)
            }
            Stmt::ForIn { var, var2, iter, body, span } => {
                let iter_val = self.eval_expr(iter, env)?;
                let bind_and_run = |this: &mut Self, env: &mut EnvFrame, item: Value| -> Result<Flow, VmTrap> {
                    if let Some(v2) = var2 {
                        let (a, b) = match item {
                            Value::Tuple(mut xs) | Value::Array(mut xs) => {
                                let x0 = if !xs.is_empty() { xs.remove(0) } else { Value::Int(0) };
                                let x1 = if !xs.is_empty() { xs.remove(0) } else { Value::Int(0) };
                                (x0, x1)
                            }
                            other => (other, Value::Int(0)),
                        };
                        if var != "_" { this.env_set(env, var.clone(), a, span.line)?; }
                        if v2 != "_" { this.env_set(env, v2.clone(), b, span.line)?; }
                    } else if var != "_" {
                        this.env_set(env, var.clone(), item, span.line)?;
                    }
                    let mut blk_defers = Vec::new();
                    let mut blk_owned = Vec::new();
                    let res = this.exec_block(body, env, &mut blk_defers, &mut blk_owned);
                    let cln = this.run_scope_cleanup(env, blk_defers, blk_owned);
                    let flow = res?;
                    cln?;
                    Ok(flow)
                };
                match iter_val {
                    Value::Array(items) | Value::Tuple(items) => {
                        for it in items {
                            self.tick(span.line)?;
                            match bind_and_run(self, env, it)? {
                                Flow::None | Flow::Continue => {}
                                Flow::Break => break,
                                Flow::Return(v) => return Ok(Flow::Return(v)),
                            }
                        }
                    }
                    Value::Str(s) => {
                        for b in s.bytes() {
                            self.tick(span.line)?;
                            match bind_and_run(self, env, Value::Int(b as i64))? {
                                Flow::None | Flow::Continue => {}
                                Flow::Break => break,
                                Flow::Return(v) => return Ok(Flow::Return(v)),
                            }
                        }
                    }
                    Value::Struct { ref name, .. } => {
                        let sname = name.clone();
                        let next_fn = format!("{}::next", sname);
                        let has_fn = format!("{}::has_next", sname);
                        if self.functions.contains_key(&next_fn) {
                            let iter_cid = if let Expr::Ident { name: vname, .. } = iter {
                                self.promote_var_cell_mode(env, vname, false, span.line)?
                            } else {
                                let c = self.ref_cells.len();
                                self.ref_cells.push(iter_val);
                                c
                            };
                            let has_has_next = self.functions.contains_key(&has_fn);
                            loop {
                                self.tick(span.line)?;
                                if has_has_next {
                                    let recv = self.ref_cells[iter_cid].clone();
                                    let rb = recv.heap_bytes();
                                    self.reserve_mem(rb, span.line)?;
                                    let cont = self.call_function(&has_fn, vec![recv], vec![rb], rb, span.line)?;
                                    if !cont.as_bool() { break; }
                                }
                                let takes_mut = self.functions.get(&next_fn)
                                    .and_then(|f| f.params.first())
                                    .is_some_and(|p| p.ty.name.starts_with("&mut "));
                                let arg0 = if takes_mut {
                                    Value::Ref(iter_cid)
                                } else {
                                    self.ref_cells[iter_cid].clone()
                                };
                                let ab = arg0.heap_bytes();
                                self.reserve_mem(ab, span.line)?;
                                let nv = self.call_function(&next_fn, vec![arg0], vec![ab], ab, span.line)?;
                                let item_opt = if has_has_next {
                                    Some(nv)
                                } else {
                                    match nv {
                                        Value::Enum { variant, mut fields, .. } if variant == "Some" => {
                                            Some(if fields.is_empty() { Value::Int(0) } else { fields.remove(0) })
                                        }
                                        Value::Enum { variant, .. } if variant == "None" => None,
                                        Value::Struct { mut fields, .. } => {
                                            let is_some = fields.get("is_some").or_else(|| fields.get("has_val")).map(Value::as_bool).unwrap_or(false);
                                            if is_some {
                                                Some(fields.remove("val").or_else(|| fields.remove("value")).unwrap_or(Value::Int(0)))
                                            } else {
                                                None
                                            }
                                        }
                                        _ => None,
                                    }
                                };
                                let Some(it) = item_opt else { break; };
                                match bind_and_run(self, env, it)? {
                                    Flow::None | Flow::Continue => {}
                                    Flow::Break => break,
                                    Flow::Return(v) => return Ok(Flow::Return(v)),
                                }
                            }
                        }
                    }
                    _ => {}
                }
                Ok(Flow::None)
            }
            Stmt::If { cond, then_body, else_body, span } => {
                self.tick(span.line)?;
                let mut blk_defers = Vec::new();
                let mut blk_owned = Vec::new();
                let res = if self.eval_expr(cond, env)?.as_bool() {
                    self.exec_block(then_body, env, &mut blk_defers, &mut blk_owned)
                } else {
                    self.exec_block(else_body, env, &mut blk_defers, &mut blk_owned)
                };
                let cln = self.run_scope_cleanup(env, blk_defers, blk_owned);
                let flow = res?;
                cln?;
                Ok(flow)
            }
            Stmt::While { cond, invariant, decreases: _, body, span } => {
                loop {
                    self.tick(span.line)?;
                    if let Some(inv) = invariant {
                        if !self.eval_expr(inv, env)?.as_bool() {
                            return Err(VmTrap {
                                exit_code: TRAP_CONTRACT,
                                code: "E_VM_INVARIANT",
                                line: inv.span().line,
                                message: "`while invariant` 루프 불변식이 위반되었습니다.".to_string(),
                            });
                        }
                    }
                    if !self.eval_expr(cond, env)?.as_bool() {
                        break;
                    }
                    let mut blk_defers = Vec::new();
                    let mut blk_owned = Vec::new();
                    let res = self.exec_block(body, env, &mut blk_defers, &mut blk_owned);
                    let cln = self.run_scope_cleanup(env, blk_defers, blk_owned);
                    let flow = res?;
                    cln?;
                    match flow {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::None)
            }
            Stmt::Prove { expr, span } => {
                self.tick(span.line)?;
                if !self.eval_expr(expr, env)?.as_bool() {
                    self.record_witness("prove", expr, env);
                    return Err(VmTrap {
                        exit_code: TRAP_CONTRACT,
                        code: "E_VM_PROVE",
                        line: span.line,
                        message: "`prove { ... }` 정적 보조정리가 런타임에서 거짓으로 평가되었습니다.".to_string(),
                    });
                }
                Ok(Flow::None)
            }
            Stmt::Loop { body, span } => {
                loop {
                    self.tick(span.line)?;
                    let mut blk_defers = Vec::new();
                    let mut blk_owned = Vec::new();
                    let res = self.exec_block(body, env, &mut blk_defers, &mut blk_owned);
                    let cln = self.run_scope_cleanup(env, blk_defers, blk_owned);
                    let flow = res?;
                    cln?;
                    match flow {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::None)
            }
            Stmt::Match { subject, arms, span } => {
                self.tick(span.line)?;
                let subj = self.eval_expr(subject, env)?;
                for arm in arms {
                    let mut bindings = Vec::new();
                    if self.match_pattern(&arm.pattern, &subj, &mut bindings) {
                        if let Some(guard) = &arm.guard {
                            let mut guard_env = EnvFrame {
                                vars: env.vars.clone(),
                                ref_cells: env.ref_cells.clone(),
                                owned_cells: Vec::new(),
                                bytes: 0,
                            };
                            for (bn, bv) in &bindings {
                                guard_env.vars.insert(bn.clone(), bv.clone());
                            }
                            if !self.eval_expr(guard, &mut guard_env)?.as_bool() {
                                continue;
                            }
                        }
                        for (bn, bv) in bindings {
                            let fb = bv.heap_bytes();
                            if fb > 0 {
                                self.check_mem_available(fb, span.line)?;
                            }
                            self.env_set(env, bn, bv, span.line)?;
                        }
                        let mut blk_defers = Vec::new();
                        let mut blk_owned = Vec::new();
                        let res = self.exec_block(&arm.body, env, &mut blk_defers, &mut blk_owned);
                        let cln = self.run_scope_cleanup(env, blk_defers, blk_owned);
                        let flow = res?;
                        cln?;
                        return Ok(flow);
                    }
                }
                Ok(Flow::None)
            }
            Stmt::Defer { body, span } => {
                let db = DEFER_ENTRY_BYTES.saturating_add(stmt_tree_bytes(
                    body,
                    HEAP_BUDGET.saturating_add(1),
                    0,
                ));
                self.reserve_mem(db, span.line)?;
                defers.push((body.clone(), db));
                Ok(Flow::None)
            }
            Stmt::Region { body, .. } | Stmt::Unsafe { body, .. } => {
                let mut inner_defers = Vec::new();
                let mut inner_owned = Vec::new();
                let flow_res = self.exec_block(body, env, &mut inner_defers, &mut inner_owned);
                let cleanup_res = self.run_scope_cleanup(env, inner_defers, inner_owned);
                match (flow_res, cleanup_res) {
                    (Ok(flow), Ok(())) => Ok(flow),
                    (Err(t), _) => Err(t),
                    (Ok(_), Err(t)) => Err(t),
                }
            }
            Stmt::Break { .. } => Ok(Flow::Break),
            Stmt::Continue { .. } => Ok(Flow::Continue),
            Stmt::Return { value, span } => {
                self.tick(span.line)?;
                let v = match value {
                    Some(e) => self.eval_expr(e, env)?,
                    None => Value::Int(0),
                };
                Ok(Flow::Return(v))
            }
            Stmt::ExprStmt { expr, span } => {
                self.tick(span.line)?;
                let _ = self.eval_expr(expr, env)?;
                Ok(Flow::None)
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr, env: &mut EnvFrame) -> Result<Value, VmTrap> {
        match expr {
            Expr::Int { value, .. } => Ok(Value::Int(*value)),
            Expr::Float { value, .. } => Ok(Value::Float(*value)),
            Expr::F128Lit { raw, .. } => Ok(crate::builtins_v55::f128_parse(raw)),
            Expr::Bool { value, .. } => Ok(Value::Bool(*value)),
            Expr::Str { value, span } => {
                self.check_mem_available(VALUE_SLOT_BYTES.saturating_add(value.len()), span.line)?;
                Ok(Value::Str(value.clone()))
            }
            Expr::Ident { name, span } => {
                if let Some(&cid) = env.ref_cells.get(name) {
                    if let Some(v) = self.ref_cells.get(cid) {
                        return Ok(v.clone());
                    }
                }
                if let Some(v) = env.vars.get(name) {
                    let b = v.heap_bytes();
                    if b > 0 {
                        self.check_mem_available(b, span.line)?;
                    }
                    return Ok(v.clone());
                }
                if let Some(v) = self.consts.get(name) {
                    let b = v.heap_bytes();
                    if b > 0 {
                        self.check_mem_available(b, span.line)?;
                    }
                    return Ok(v.clone());
                }
                if self.functions.contains_key(name) {
                    return Ok(Value::FnRef(name.clone()));
                }
                Err(VmTrap {
                    exit_code: 1,
                    code: "E_VM_UNKNOWN_VAR",
                    line: span.line,
                    message: format!("정의되지 않은 변수 `{}`입니다.", name),
                })
            }
            Expr::Unary { op, operand, span } => {
                let v = self.eval_expr(operand, env)?;
                match op {
                    UnaryOp::Neg => match v {
                        Value::Float(f) => Ok(Value::Float(-f)),
                        Value::Struct { ref name, .. } => {
                            let mname = format!("{}::neg", name);
                            if self.functions.contains_key(&mname) {
                                let vb = v.heap_bytes();
                                self.reserve_mem(vb, span.line)?;
                                return self.call_function(&mname, vec![v], vec![vb], vb, span.line);
                            }
                            if name == "F128" {
                                if let Some((h, l)) = crate::builtins_v55::f128_extract(&v) {
                                    return Ok(crate::builtins_v55::f128_val(-h, -l));
                                }
                            }
                            Ok(Value::Int(0))
                        }
                        _ => Ok(Value::Int(v.as_i64().wrapping_neg())),
                    },
                    UnaryOp::Not => Ok(Value::Bool(!v.as_bool())),
                }
            }
            Expr::Binary { op, left, right, span } => {
                if matches!(op, BinOp::And) {
                    let lv = self.eval_expr(left, env)?.as_bool();
                    if !lv {
                        return Ok(Value::Bool(false));
                    }
                    return Ok(Value::Bool(self.eval_expr(right, env)?.as_bool()));
                }
                if matches!(op, BinOp::Or) {
                    let lv = self.eval_expr(left, env)?.as_bool();
                    if lv {
                        return Ok(Value::Bool(true));
                    }
                    return Ok(Value::Bool(self.eval_expr(right, env)?.as_bool()));
                }
                let lv = self.eval_expr(left, env)?;
                let rv = self.eval_expr(right, env)?;
                if let Value::Struct { ref name, .. } = lv {
                    let op_m = match op {
                        BinOp::Add => Some("add"),
                        BinOp::Sub => Some("sub"),
                        BinOp::Mul => Some("mul"),
                        BinOp::Div => Some("div"),
                        BinOp::Rem => Some("rem"),
                        BinOp::Eq | BinOp::Ne => Some("eq"),
                        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Some("cmp"),
                        _ => None,
                    };
                    if let Some(m) = op_m {
                        let mname = format!("{}::{}", name, m);
                        if self.functions.contains_key(&mname) {
                            let lb = lv.heap_bytes();
                            let rb = rv.heap_bytes();
                            let tot = lb.saturating_add(rb);
                            self.reserve_mem(tot, span.line)?;
                            let res = self.call_function(&mname, vec![lv, rv], vec![lb, rb], tot, span.line)?;
                            return Ok(match op {
                                BinOp::Eq => Value::Bool(res.as_bool()),
                                BinOp::Ne => Value::Bool(!res.as_bool()),
                                BinOp::Lt => Value::Bool(res.as_i64() < 0),
                                BinOp::Le => Value::Bool(res.as_i64() <= 0),
                                BinOp::Gt => Value::Bool(res.as_i64() > 0),
                                BinOp::Ge => Value::Bool(res.as_i64() >= 0),
                                _ => res,
                            });
                        }
                    }
                    if name == "F128" {
                        if let (Some(a), Some(b)) = (
                            crate::builtins_v55::f128_extract(&lv),
                            crate::builtins_v55::f128_extract(&rv),
                        ) {
                            return Ok(match op {
                                BinOp::Add => { let (h, l) = crate::builtins_v55::dd_add(a, b); crate::builtins_v55::f128_val(h, l) }
                                BinOp::Sub => { let (h, l) = crate::builtins_v55::dd_sub(a, b); crate::builtins_v55::f128_val(h, l) }
                                BinOp::Mul => { let (h, l) = crate::builtins_v55::dd_mul(a, b); crate::builtins_v55::f128_val(h, l) }
                                BinOp::Div => { let (h, l) = crate::builtins_v55::dd_div(a, b); crate::builtins_v55::f128_val(h, l) }
                                BinOp::Eq => Value::Bool(crate::builtins_v55::dd_cmp(a, b) == 0),
                                BinOp::Ne => Value::Bool(crate::builtins_v55::dd_cmp(a, b) != 0),
                                BinOp::Lt => Value::Bool(crate::builtins_v55::dd_cmp(a, b) < 0),
                                BinOp::Le => Value::Bool(crate::builtins_v55::dd_cmp(a, b) <= 0),
                                BinOp::Gt => Value::Bool(crate::builtins_v55::dd_cmp(a, b) > 0),
                                BinOp::Ge => Value::Bool(crate::builtins_v55::dd_cmp(a, b) >= 0),
                                _ => Value::Int(0),
                            });
                        }
                    }
                }
                if let (Value::Str(ref a), Value::Str(ref b)) = (&lv, &rv) {
                    match op {
                        BinOp::Add => {
                            let need = VALUE_SLOT_BYTES.saturating_add(a.len()).saturating_add(b.len());
                            self.check_mem_available(need, span.line)?;
                            let mut s = String::with_capacity(a.len() + b.len());
                            s.push_str(a);
                            s.push_str(b);
                            return Ok(Value::Str(s));
                        }
                        BinOp::Eq => return Ok(Value::Bool(a == b)),
                        BinOp::Ne => return Ok(Value::Bool(a != b)),
                        BinOp::Lt => return Ok(Value::Bool(a < b)),
                        BinOp::Le => return Ok(Value::Bool(a <= b)),
                        BinOp::Gt => return Ok(Value::Bool(a > b)),
                        BinOp::Ge => return Ok(Value::Bool(a >= b)),
                        _ => {}
                    }
                }
                if matches!(op, BinOp::Eq) {
                    return Ok(Value::Bool(lv.eq_value(&rv)));
                }
                if matches!(op, BinOp::Ne) {
                    return Ok(Value::Bool(!lv.eq_value(&rv)));
                }
                if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                    let a = lv.as_f64_arith();
                    let b = rv.as_f64_arith();
                    return Ok(match op {
                        BinOp::Add => Value::Float(a + b),
                        BinOp::Sub => Value::Float(a - b),
                        BinOp::Mul => Value::Float(a * b),
                        BinOp::Div => Value::Float(a / b),
                        BinOp::Rem => Value::Float(a % b),
                        BinOp::Eq => Value::Bool(a == b),
                        BinOp::Ne => Value::Bool(a != b),
                        BinOp::Lt => Value::Bool(a < b),
                        BinOp::Le => Value::Bool(a <= b),
                        BinOp::Gt => Value::Bool(a > b),
                        BinOp::Ge => Value::Bool(a >= b),
                        _ => Value::Int(0),
                    });
                }
                let a = lv.as_i64();
                let b = rv.as_i64();
                match op {
                    BinOp::Add => Ok(Value::Int(a.wrapping_add(b))),
                    BinOp::Sub => Ok(Value::Int(a.wrapping_sub(b))),
                    BinOp::Mul => Ok(Value::Int(a.wrapping_mul(b))),
                    BinOp::Div => {
                        if b == 0 {
                            return Err(VmTrap {
                                exit_code: TRAP_DIV_ZERO,
                                code: "E_VM_DIV_ZERO",
                                line: span.line,
                                message: "0으로 나누기 예외가 발생했습니다.".to_string(),
                            });
                        }
                        Ok(Value::Int(a.wrapping_div(b)))
                    }
                    BinOp::Rem => {
                        if b == 0 {
                            return Err(VmTrap {
                                exit_code: TRAP_DIV_ZERO,
                                code: "E_VM_DIV_ZERO",
                                line: span.line,
                                message: "0으로 나머지 연산 예외가 발생했습니다.".to_string(),
                            });
                        }
                        Ok(Value::Int(a.wrapping_rem(b)))
                    }
                    BinOp::Eq => Ok(Value::Bool(a == b)),
                    BinOp::Ne => Ok(Value::Bool(a != b)),
                    BinOp::Lt => Ok(Value::Bool(a < b)),
                    BinOp::Le => Ok(Value::Bool(a <= b)),
                    BinOp::Gt => Ok(Value::Bool(a > b)),
                    BinOp::Ge => Ok(Value::Bool(a >= b)),
                    BinOp::BitAnd => Ok(Value::Int(a & b)),
                    BinOp::BitOr => Ok(Value::Int(a | b)),
                    BinOp::BitXor => Ok(Value::Int(a ^ b)),
                    BinOp::Shl => Ok(Value::Int(a.wrapping_shl((b & 63) as u32))),
                    BinOp::Shr => Ok(Value::Int(a.wrapping_shr((b & 63) as u32))),
                    _ => Ok(Value::Int(0)),
                }
            }
            Expr::Call { callee, args, span } => {
                // Closure variable invocation (`ref_cells` 우선 조회로 FnMut 패리티 보장)
                let closure_opt = self.env_get_val(env, callee).and_then(|v| match v {
                    Value::Closure { params, body, captures, capture_cells } => {
                        Some((params.clone(), body.clone(), captures.clone(), capture_cells.clone()))
                    }
                    _ => None,
                });
                if let Some((params, body, captures, capture_cells)) = closure_opt {
                    let (evaluated, per_arg_bytes, total_arg_bytes) =
                        self.eval_args(args, env, span.line)?;
                    return self.call_closure(
                        &params,
                        &body,
                        &captures,
                        &capture_cells,
                        evaluated,
                        per_arg_bytes,
                        total_arg_bytes,
                        span.line,
                    );
                }
                let (evaluated, per_arg_bytes, total_arg_bytes) =
                    self.eval_args(args, env, span.line)?;
                if self.externs.contains(callee) {
                    self.release_mem(total_arg_bytes);
                    return Err(VmTrap {
                        exit_code: TRAP_EFFECT_DENIED,
                        code: "E_VM_EFFECT_DENIED",
                        line: span.line,
                        message: format!(
                            "브라우저 WASM 샌드박스에서는 네이티브 `extern \"C\"` FFI 함수 `{}` 호출이 차단됩니다.",
                            callee
                        ),
                    });
                }
                if self.functions.contains_key(callee) {
                    return self.call_function(
                        callee,
                        evaluated,
                        per_arg_bytes,
                        total_arg_bytes,
                        span.line,
                    );
                }
                let res = self.call_builtin(callee, evaluated, span.line);
                self.release_mem(total_arg_bytes);
                res
            }
            Expr::CallExpr { callee, args, span } => {
                // `obj.method(args)` impl 메서드 & 내장 String/Array/Tuple/F128 메서드 디스패치
                if let Expr::Field { obj, field, .. } = callee.as_ref() {
                    let recv_raw = self.eval_expr(obj, env)?;
                    let recv = self.deref_if_ref(&recv_raw).clone();
                    if let Value::Struct { ref name, .. } = recv {
                        let mname = format!("{}::{}", name, field);
                        if self.functions.contains_key(&mname) {
                            let takes_mut = self.functions.get(&mname)
                                .and_then(|f| f.params.first())
                                .is_some_and(|p| p.ty.name.starts_with("&mut "));
                            let self_arg = if takes_mut {
                                if let Value::Ref(cid) = recv_raw {
                                    Value::Ref(cid)
                                } else if let Expr::Ident { name: vname, .. } = obj.as_ref() {
                                    Value::Ref(self.promote_var_cell_mode(env, vname, false, span.line)?)
                                } else {
                                    recv
                                }
                            } else {
                                recv
                            };
                            let rb = self_arg.heap_bytes();
                            self.reserve_mem(rb, span.line)?;
                            let (mut evaluated, mut per_arg_bytes, mut total_arg_bytes) =
                                match self.eval_args(args, env, span.line) {
                                    Ok(v) => v,
                                    Err(t) => {
                                        self.release_mem(rb);
                                        return Err(t);
                                    }
                                };
                            evaluated.insert(0, self_arg);
                            per_arg_bytes.insert(0, rb);
                            total_arg_bytes = total_arg_bytes.saturating_add(rb);
                            return self.call_function(
                                &mname,
                                evaluated,
                                per_arg_bytes,
                                total_arg_bytes,
                                span.line,
                            );
                        }
                        if name == "F128" {
                            if let Some(dd) = crate::builtins_v55::f128_extract(&recv) {
                                let (evaluated, _, total_arg_bytes) = self.eval_args(args, env, span.line)?;
                                let res = crate::builtins_v55::f128_method_call(dd, field, &evaluated);
                                self.release_mem(total_arg_bytes);
                                if let Some(v) = res {
                                    return Ok(v);
                                }
                            }
                        }
                    }
                    if let Value::Str(ref s) = recv {
                        let (evaluated, _, total_arg_bytes) = self.eval_args(args, env, span.line)?;
                        let s0 = match evaluated.first() { Some(Value::Str(x)) => x.as_str(), _ => "" };
                        let s1 = match evaluated.get(1) { Some(Value::Str(x)) => x.as_str(), _ => "" };
                        let res = match field.as_str() {
                            "len" => Some(Value::Int(s.len() as i64)),
                            "is_empty" => Some(Value::Bool(s.is_empty())),
                            "contains" => Some(Value::Bool(s.contains(s0))),
                            "starts_with" => Some(Value::Bool(s.starts_with(s0))),
                            "ends_with" => Some(Value::Bool(s.ends_with(s0))),
                            "to_upper" | "to_uppercase" => Some(Value::Str(s.to_uppercase())),
                            "to_lower" | "to_lowercase" => Some(Value::Str(s.to_lowercase())),
                            "trim" => Some(Value::Str(s.trim().to_string())),
                            "replace" => Some(Value::Str(s.replace(s0, s1))),
                            "find" => Some(Value::Int(s.find(s0).map(|i| i as i64).unwrap_or(-1))),
                            _ => None,
                        };
                        self.release_mem(total_arg_bytes);
                        if let Some(v) = res {
                            return Ok(v);
                        }
                    }
                    if let Value::Array(ref items) | Value::Tuple(ref items) = recv {
                        match field.as_str() {
                            "len" => return Ok(Value::Int(items.len() as i64)),
                            "is_empty" => return Ok(Value::Bool(items.is_empty())),
                            _ => {}
                        }
                    }
                    let cv = match recv {
                        Value::Struct { mut fields, .. } => fields.remove(field).unwrap_or(Value::Int(0)),
                        _ => Value::Int(0),
                    };
                    let cv_bytes = cv.heap_bytes();
                    self.reserve_mem(cv_bytes, span.line)?;
                    let (evaluated, per_arg_bytes, total_arg_bytes) =
                        match self.eval_args(args, env, span.line) {
                            Ok(v) => v,
                            Err(t) => {
                                self.release_mem(cv_bytes);
                                return Err(t);
                            }
                        };
                    let res = match cv {
                        Value::Closure { params, body, captures, capture_cells } => self.call_closure(
                            &params,
                            &body,
                            &captures,
                            &capture_cells,
                            evaluated,
                            per_arg_bytes,
                            total_arg_bytes,
                            span.line,
                        ),
                        Value::FnRef(fname) => self.call_function(
                            &fname,
                            evaluated,
                            per_arg_bytes,
                            total_arg_bytes,
                            span.line,
                        ),
                        _ => {
                            self.release_mem(total_arg_bytes);
                            Err(VmTrap {
                                exit_code: 1,
                                code: "E_VM_NOT_CALLABLE",
                                line: span.line,
                                message: format!("호출 가능한 메서드 또는 클로저 `{}`가 아닙니다.", field),
                            })
                        }
                    };
                    self.release_mem(cv_bytes);
                    return res;
                }
                let cv = self.eval_expr(callee, env)?;
                let cv_bytes = cv.heap_bytes();
                self.reserve_mem(cv_bytes, span.line)?;
                let (evaluated, per_arg_bytes, total_arg_bytes) =
                    match self.eval_args(args, env, span.line) {
                        Ok(v) => v,
                        Err(t) => {
                            self.release_mem(cv_bytes);
                            return Err(t);
                        }
                    };
                let res = match cv {
                    Value::Closure { params, body, captures, capture_cells } => self.call_closure(
                        &params,
                        &body,
                        &captures,
                        &capture_cells,
                        evaluated,
                        per_arg_bytes,
                        total_arg_bytes,
                        span.line,
                    ),
                    Value::FnRef(fname) => self.call_function(
                        &fname,
                        evaluated,
                        per_arg_bytes,
                        total_arg_bytes,
                        span.line,
                    ),
                    _ => {
                        self.release_mem(total_arg_bytes);
                        Err(VmTrap {
                            exit_code: 1,
                            code: "E_VM_NOT_CALLABLE",
                            line: span.line,
                            message: "호출 가능한 함수 또는 클로저가 아닙니다.".to_string(),
                        })
                    }
                };
                self.release_mem(cv_bytes);
                res
            }
            Expr::Field { obj, field, .. } => {
                if let Expr::Ident { name, .. } = obj.as_ref() {
                    if let Some(raw) = self.env_get_val(env, name) {
                        match self.deref_if_ref(raw) {
                            Value::Struct { fields, .. } => {
                                return Ok(fields.get(field).cloned().unwrap_or(Value::Int(0)));
                            }
                            Value::Tuple(items) => {
                                if let Ok(idx) = field.parse::<usize>() {
                                    return Ok(items.get(idx).cloned().unwrap_or(Value::Int(0)));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let ov_raw = self.eval_expr(obj, env)?;
                let ov = self.deref_if_ref(&ov_raw).clone();
                match ov {
                    Value::Struct { mut fields, .. } => {
                        Ok(fields.remove(field).unwrap_or(Value::Int(0)))
                    }
                    Value::Tuple(mut items) => {
                        if let Ok(idx) = field.parse::<usize>() {
                            if idx < items.len() {
                                return Ok(items.swap_remove(idx));
                            }
                        }
                        Ok(Value::Int(0))
                    }
                    _ => Ok(Value::Int(0)),
                }
            }
            Expr::Index { obj, index, span } => {
                if let Expr::Ident { name, .. } = obj.as_ref() {
                    let idx = self.eval_expr(index, env)?.as_i64();
                    if let Some(raw) = self.env_get_val(env, name) {
                        match self.deref_if_ref(raw) {
                            Value::Array(items) | Value::Tuple(items) => {
                                let len = items.len();
                                let u = usize::try_from(idx).ok().filter(|&u| u < len).ok_or_else(|| VmTrap {
                                    exit_code: TRAP_OOB,
                                    code: "E_VM_OOB",
                                    line: span.line,
                                    message: format!("배열 인덱스 범위 초과: index={}, len={}", idx, len),
                                })?;
                                return Ok(items[u].clone());
                            }
                            Value::Str(s) => {
                                let b = s.as_bytes();
                                let u = usize::try_from(idx).ok().filter(|&u| u < b.len()).ok_or_else(|| VmTrap {
                                    exit_code: TRAP_OOB,
                                    code: "E_VM_OOB",
                                    line: span.line,
                                    message: format!("문자열 인덱스 범위 초과: index={}, len={}", idx, b.len()),
                                })?;
                                return Ok(Value::Int(b[u] as i64));
                            }
                            _ => {}
                        }
                    }
                }
                let ov_raw = self.eval_expr(obj, env)?;
                let ov = self.deref_if_ref(&ov_raw).clone();
                let idx = self.eval_expr(index, env)?.as_i64();
                match ov {
                    Value::Array(mut items) | Value::Tuple(mut items) => {
                        let len = items.len();
                        let u = usize::try_from(idx).ok().filter(|&u| u < len).ok_or_else(|| VmTrap {
                            exit_code: TRAP_OOB,
                            code: "E_VM_OOB",
                            line: span.line,
                            message: format!("배열 인덱스 범위 초과: index={}, len={}", idx, len),
                        })?;
                        Ok(items.swap_remove(u))
                    }
                    Value::Str(s) => {
                        let b = s.as_bytes();
                        let u = usize::try_from(idx).ok().filter(|&u| u < b.len()).ok_or_else(|| VmTrap {
                            exit_code: TRAP_OOB,
                            code: "E_VM_OOB",
                            line: span.line,
                            message: format!("문자열 인덱스 범위 초과: index={}, len={}", idx, b.len()),
                        })?;
                        Ok(Value::Int(b[u] as i64))
                    }
                    Value::Int(ptr) => {
                        let byte_off = self.checked_scaled_offset(idx, 8, span.line)?;
                        let (slot, off) = self.resolve_slot(ptr, byte_off, 8, false, span.line)?;
                        let mut buf = [0u8; 8];
                        buf.copy_from_slice(&self.heap[slot].data[off..off + 8]);
                        Ok(Value::Int(i64::from_le_bytes(buf)))
                    }
                    _ => Ok(Value::Int(0)),
                }
            }
            Expr::Slice { obj, start, end, inclusive, span } => {
                let ov_raw = self.eval_expr(obj, env)?;
                let ov = self.deref_if_ref(&ov_raw).clone();
                let s_opt = match start {
                    Some(e) => Some(self.eval_expr(e, env)?.as_i64()),
                    None => None,
                };
                let e_opt = match end {
                    Some(e) => Some(self.eval_expr(e, env)?.as_i64()),
                    None => None,
                };
                match ov {
                    Value::Str(s) => {
                        let n = s.len();
                        let lo = s_opt.map(|v| v.max(0) as usize).unwrap_or(0).min(n);
                        let hi_raw = e_opt
                            .map(|v| if *inclusive { v.saturating_add(1) } else { v }.max(0) as usize)
                            .unwrap_or(n)
                            .min(n);
                        let hi = hi_raw.max(lo);
                        let mut lo_c = lo;
                        while lo_c < n && !s.is_char_boundary(lo_c) { lo_c += 1; }
                        let mut hi_c = hi.max(lo_c);
                        while hi_c > lo_c && !s.is_char_boundary(hi_c) { hi_c -= 1; }
                        let sub = s[lo_c..hi_c].to_string();
                        self.check_mem_available(VALUE_SLOT_BYTES.saturating_add(sub.len()), span.line)?;
                        Ok(Value::Str(sub))
                    }
                    Value::Array(items) | Value::Tuple(items) => {
                        let n = items.len();
                        let lo = s_opt.map(|v| v.max(0) as usize).unwrap_or(0).min(n);
                        let hi = e_opt
                            .map(|v| if *inclusive { v.saturating_add(1) } else { v }.max(0) as usize)
                            .unwrap_or(n)
                            .min(n)
                            .max(lo);
                        Ok(Value::Array(items[lo..hi].to_vec()))
                    }
                    _ => Ok(Value::Str(String::new())),
                }
            }
            Expr::ArrayLit { items, span } => {
                let header_b = VALUE_SLOT_BYTES
                    .saturating_add(items.len().saturating_mul(VALUE_SLOT_BYTES));
                self.reserve_mem(header_b, span.line)?;
                let mut reserved = header_b;
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    let v = match self.eval_expr(it, env) {
                        Ok(v) => v,
                        Err(t) => {
                            self.release_mem(reserved);
                            return Err(t);
                        }
                    };
                    let vb = v.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 1);
                    if let Err(t) = self.reserve_mem(vb, span.line) {
                        self.release_mem(reserved);
                        return Err(t);
                    }
                    reserved = reserved.saturating_add(vb);
                    out.push(v);
                }
                self.release_mem(reserved);
                Ok(Value::Array(out))
            }
            Expr::TupleLit { items, span } => {
                let header_b = VALUE_SLOT_BYTES
                    .saturating_add(items.len().saturating_mul(VALUE_SLOT_BYTES));
                self.reserve_mem(header_b, span.line)?;
                let mut reserved = header_b;
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    let v = match self.eval_expr(it, env) {
                        Ok(v) => v,
                        Err(t) => {
                            self.release_mem(reserved);
                            return Err(t);
                        }
                    };
                    let vb = v.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 1);
                    if let Err(t) = self.reserve_mem(vb, span.line) {
                        self.release_mem(reserved);
                        return Err(t);
                    }
                    reserved = reserved.saturating_add(vb);
                    out.push(v);
                }
                self.release_mem(reserved);
                Ok(Value::Tuple(out))
            }
            Expr::StructLit { name, fields, span } => {
                let header_b = VALUE_SLOT_BYTES
                    .saturating_add(name.len())
                    .saturating_add(fields.len().saturating_mul(MAP_ENTRY_BYTES));
                self.reserve_mem(header_b, span.line)?;
                let mut reserved = header_b;
                let mut map = HashMap::with_capacity(fields.len());
                for (k, v) in fields {
                    let val = match self.eval_expr(v, env) {
                        Ok(val) => val,
                        Err(t) => {
                            self.release_mem(reserved);
                            return Err(t);
                        }
                    };
                    let vb = k
                        .len()
                        .saturating_add(val.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 1));
                    if let Err(t) = self.reserve_mem(vb, span.line) {
                        self.release_mem(reserved);
                        return Err(t);
                    }
                    reserved = reserved.saturating_add(vb);
                    map.insert(k.clone(), val);
                }
                self.release_mem(reserved);
                Ok(Value::Struct { name: name.clone(), fields: map })
            }
            Expr::EnumLit { enum_name, variant, args, span } => {
                let assoc = format!("{}::{}", enum_name, variant);
                if self.functions.contains_key(&assoc) {
                    let (evaluated, per_arg_bytes, total_arg_bytes) =
                        self.eval_args(args, env, span.line)?;
                    return self.call_function(&assoc, evaluated, per_arg_bytes, total_arg_bytes, span.line);
                }
                if enum_name == "String" {
                    let (evaluated, _, total_arg_bytes) = self.eval_args(args, env, span.line)?;
                    let res = match variant.as_str() {
                        "new" => Some(Value::Str(String::new())),
                        "from" => Some(match evaluated.into_iter().next() {
                            Some(Value::Str(s)) => Value::Str(s),
                            Some(Value::Int(n)) => Value::Str(n.to_string()),
                            Some(Value::Float(f)) => Value::Str(crate::v8_compat::fmt_f64_compact(f, "")),
                            Some(Value::Bool(b)) => Value::Str(String::from(if b { "true" } else { "false" })),
                            _ => Value::Str(String::new()),
                        }),
                        _ => None,
                    };
                    self.release_mem(total_arg_bytes);
                    if let Some(v) = res { return Ok(v); }
                }
                if enum_name == "F128" {
                    let (evaluated, _, total_arg_bytes) = self.eval_args(args, env, span.line)?;
                    let res = crate::builtins_v55::f128_assoc_call(variant, &evaluated);
                    self.release_mem(total_arg_bytes);
                    if let Some(v) = res { return Ok(v); }
                }
                let header_b = VALUE_SLOT_BYTES
                    .saturating_add(enum_name.len())
                    .saturating_add(variant.len())
                    .saturating_add(args.len().saturating_mul(VALUE_SLOT_BYTES));
                self.reserve_mem(header_b, span.line)?;
                let mut reserved = header_b;
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    let v = match self.eval_expr(a, env) {
                        Ok(v) => v,
                        Err(t) => {
                            self.release_mem(reserved);
                            return Err(t);
                        }
                    };
                    let vb = v.heap_bytes_capped(HEAP_BUDGET.saturating_add(1), 1);
                    if let Err(t) = self.reserve_mem(vb, span.line) {
                        self.release_mem(reserved);
                        return Err(t);
                    }
                    reserved = reserved.saturating_add(vb);
                    vals.push(v);
                }
                self.release_mem(reserved);
                Ok(Value::Enum {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    fields: vals,
                })
            }
            Expr::IfExpr { cond, then_branch, else_branch, span } => {
                let branch = if self.eval_expr(cond, env)?.as_bool() {
                    then_branch
                } else {
                    else_branch
                };
                self.eval_block_as_expr(branch, env, span.line)
            }
            Expr::MatchExpr { subject, arms, span } => {
                let subj = self.eval_expr(subject, env)?;
                for arm in arms {
                    let mut bindings = Vec::new();
                    if self.match_pattern(&arm.pattern, &subj, &mut bindings) {
                        if let Some(guard) = &arm.guard {
                            let mut guard_env = EnvFrame {
                                vars: env.vars.clone(),
                                ref_cells: env.ref_cells.clone(),
                                owned_cells: Vec::new(),
                                bytes: 0,
                            };
                            for (bn, bv) in &bindings {
                                guard_env.vars.insert(bn.clone(), bv.clone());
                            }
                            if !self.eval_expr(guard, &mut guard_env)?.as_bool() {
                                continue;
                            }
                        }
                        for (bn, bv) in bindings {
                            let fb = bv.heap_bytes();
                            if fb > 0 { self.check_mem_available(fb, span.line)?; }
                            self.env_set(env, bn, bv, span.line)?;
                        }
                        return self.eval_block_as_expr(&arm.body, env, span.line);
                    }
                }
                Ok(Value::Int(0))
            }
            Expr::Closure { params, body, span, .. } => {
                let params_b = params
                    .iter()
                    .fold(params.len().saturating_mul(MAP_ENTRY_BYTES), |acc, p| {
                        acc.saturating_add(p.len())
                    });
                let body_b = stmt_tree_bytes(body, HEAP_BUDGET.saturating_add(1), 0);
                let capture_b = map_env_bytes(&env.vars);
                let total_b = VALUE_SLOT_BYTES
                    .saturating_add(params_b)
                    .saturating_add(body_b)
                    .saturating_add(capture_b);
                self.check_mem_available(total_b, span.line)?;
                let mut mutated = HashSet::new();
                collect_mutated_vars_stmts(body, &mut mutated);
                let mut capture_cells = env.ref_cells.clone();
                for vn in mutated {
                    if !params.contains(&vn) && env.vars.contains_key(&vn) {
                        let cid = self.promote_var_cell_mode(env, &vn, false, span.line)?;
                        capture_cells.insert(vn, cid);
                    }
                }
                let mut captures = env.vars.clone();
                for (k, &cid) in &capture_cells {
                    if let Some(v) = self.ref_cells.get(cid) {
                        captures.insert(k.clone(), v.clone());
                    }
                }
                Ok(Value::Closure {
                    params: params.clone(),
                    body: body.clone(),
                    captures,
                    capture_cells,
                })
            }
            Expr::AddrOf { name, span, .. } => {
                let cid = self.promote_var_cell(env, name, span.line)?;
                Ok(Value::Ref(cid))
            }
            Expr::Deref { operand, span } => {
                let v = self.eval_expr(operand, env)?;
                match v {
                    Value::Ref(cid) => {
                        if self.invalid_cells.contains(&cid) {
                            return Err(VmTrap {
                                exit_code: TRAP_UAF,
                                code: "E_VM_UAF",
                                line: span.line,
                                message: "이미 종료된 스택 프레임의 댕글링 참조를 역참조했습니다.".to_string(),
                            });
                        }
                        Ok(self.ref_cells.get(cid).cloned().unwrap_or(Value::Int(0)))
                    }
                    Value::Int(ptr) => {
                        let (slot, off) = self.resolve_slot(ptr, 0, 8, false, span.line)?;
                        let mut buf = [0u8; 8];
                        buf.copy_from_slice(&self.heap[slot].data[off..off + 8]);
                        Ok(Value::Int(i64::from_le_bytes(buf)))
                    }
                    _ => Err(VmTrap {
                        exit_code: TRAP_OOB,
                        code: "E_VM_OOB",
                        line: span.line,
                        message: "유효하지 않은 포인터 역참조입니다.".to_string(),
                    }),
                }
            }
            Expr::Perform { effect, op, args, span } => {
                let (eval_args, _, total_b) = self.eval_args(args, env, span.line)?;
                self.release_mem(total_b);
                let mut found: Option<(HandleArm, HashMap<String, usize>)> = None;
                for frame in self.effect_handlers.iter().rev() {
                    if let Some(arm) = frame.arms.iter().find(|a| a.effect == *effect && a.op == *op) {
                        found = Some((arm.clone(), frame.outer_refs.clone()));
                        break;
                    }
                }
                let Some((arm, outer_refs)) = found else {
                    return Err(VmTrap {
                        exit_code: 1,
                        code: "E_VM_UNHANDLED_EFFECT",
                        line: span.line,
                        message: format!("처리되지 않은 대수적 이펙트 `{}::{}`입니다.", effect, op),
                    });
                };
                let mut arm_env = EnvFrame {
                    vars: self.consts.clone(),
                    ref_cells: outer_refs,
                    owned_cells: Vec::new(),
                    bytes: self.consts_bytes,
                };
                self.reserve_mem(self.consts_bytes, span.line)?;
                for (i, an) in arm.arg_names.iter().enumerate() {
                    let av = eval_args.get(i).cloned().unwrap_or(Value::Int(0));
                    let _ = self.env_set(&mut arm_env, an.clone(), av, span.line);
                }
                let _ = self.env_set(&mut arm_env, arm.cont_name.clone(), Value::Int(1), span.line);
                self.resume_slots.push(None);
                let mut arm_defers = Vec::new();
                let mut arm_owned = Vec::new();
                let arm_res = self.exec_block(&arm.body, &mut arm_env, &mut arm_defers, &mut arm_owned);
                let _ = self.run_scope_cleanup(&mut arm_env, arm_defers, arm_owned);
                self.invalidate_env_cells(&arm_env);
                self.release_mem(arm_env.bytes);
                let resumed = self.resume_slots.pop().flatten();
                match arm_res {
                    Err(t) => Err(t),
                    Ok(Flow::Return(v)) => {
                        self.abort_value = Some(v);
                        Err(VmTrap {
                            exit_code: TRAP_EFFECT_ABORT_INTERNAL,
                            code: "E_VM_EFF_ABORT",
                            line: span.line,
                            message: String::new(),
                        })
                    }
                    Ok(_) => Ok(resumed.unwrap_or(Value::Int(0))),
                }
            }
            Expr::Handle { body, arms, span } => {
                // 바깥 프레임 변수를 공유 ref_cells로 승격하여 핸들러 arm 내부 변이가 바깥에 반영되게 함
                let names: Vec<String> = env.vars.keys().cloned().collect();
                for vn in names {
                    let _ = self.promote_var_cell(env, &vn, span.line)?;
                }
                self.effect_handlers.push(EffectHandlerFrame {
                    arms: arms.clone(),
                    outer_refs: env.ref_cells.clone(),
                });
                let res = self.eval_block_as_expr(body, env, span.line);
                self.effect_handlers.pop();
                match res {
                    Ok(v) => Ok(v),
                    Err(t) if t.exit_code == TRAP_EFFECT_ABORT_INTERNAL => {
                        Ok(self.abort_value.take().unwrap_or(Value::Int(0)))
                    }
                    Err(t) => Err(t),
                }
            }
        }
    }

    fn match_pattern(&self, pat: &MatchPattern, val: &Value, bindings: &mut Vec<(String, Value)>) -> bool {
        match pat {
            MatchPattern::Wildcard => true,
            MatchPattern::Int(n) => matches!(val, Value::Int(v) if *v == *n),
            MatchPattern::Bool(b) => matches!(val, Value::Bool(v) if *v == *b),
            MatchPattern::Str(s) => matches!(val, Value::Str(v) if v == s),
            MatchPattern::Range { start, end, inclusive } => match val {
                Value::Int(v) => if *inclusive { *v >= *start && *v <= *end } else { *v >= *start && *v < *end },
                _ => false,
            },
            MatchPattern::Or(alts) => {
                for a in alts {
                    let saved = bindings.len();
                    if self.match_pattern(a, val, bindings) {
                        return true;
                    }
                    bindings.truncate(saved);
                }
                false
            }
            MatchPattern::Tuple(pats) => match val {
                Value::Tuple(items) | Value::Array(items) if items.len() == pats.len() => {
                    let saved = bindings.len();
                    for (p, it) in pats.iter().zip(items.iter()) {
                        if !self.match_pattern(p, it, bindings) {
                            bindings.truncate(saved);
                            return false;
                        }
                    }
                    true
                }
                _ => false,
            },
            MatchPattern::EnumVariant { enum_name, variant, bindings: bnames } => {
                if let Value::Enum { enum_name: se, variant: sv, fields } = val {
                    let name_ok = enum_name.as_deref().is_none_or(|e| e == se);
                    if name_ok && variant == sv {
                        for (idx, b) in bnames.iter().enumerate() {
                            if b == "_" { continue; }
                            if let Some(fv) = fields.get(idx) {
                                bindings.push((b.clone(), fv.clone()));
                            }
                        }
                        return true;
                    }
                }
                if enum_name.is_none()
                    && bnames.is_empty()
                    && variant.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                {
                    bindings.push((variant.clone(), val.clone()));
                    return true;
                }
                false
            }
        }
    }

    fn eval_block_as_expr(
        &mut self,
        stmts: &[Stmt],
        env: &mut EnvFrame,
        line: usize,
    ) -> Result<Value, VmTrap> {
        self.reserve_mem(env.bytes, line)?;
        let outer_keys: HashSet<String> = env.vars.keys().cloned().collect();
        let mut local_env = EnvFrame {
            vars: env.vars.clone(),
            ref_cells: env.ref_cells.clone(),
            owned_cells: Vec::new(),
            bytes: env.bytes,
        };
        let mut defers = Vec::new();
        let mut owned = Vec::new();
        let mut result: Result<Value, VmTrap> = Ok(Value::Int(0));

        for (idx, s) in stmts.iter().enumerate() {
            if idx + 1 == stmts.len() {
                if let Stmt::ExprStmt { expr, span } = s {
                    result = self.tick(span.line).and_then(|_| self.eval_expr(expr, &mut local_env));
                    break;
                }
            }
            match self.exec_stmt(s, &mut local_env, &mut defers, &mut owned) {
                Ok(Flow::Return(v)) => {
                    result = Ok(v);
                    break;
                }
                Ok(Flow::None) => {}
                Ok(Flow::Break | Flow::Continue) => break,
                Err(t) => {
                    result = Err(t);
                    break;
                }
            }
        }

        let cleanup_res = self.run_scope_cleanup(&mut local_env, defers, owned);
        let mut updates: Vec<(String, Value)> = Vec::new();
        for k in &outer_keys {
            if let Some(&cid) = local_env.ref_cells.get(k) {
                env.ref_cells.insert(k.clone(), cid);
                if let Some(v) = self.ref_cells.get(cid) {
                    updates.push((k.clone(), v.clone()));
                }
            } else if let Some(v) = local_env.vars.get(k) {
                updates.push((k.clone(), v.clone()));
            }
        }
        self.release_mem(local_env.bytes);
        for (k, v) in updates {
            let _ = self.env_set(env, k, v, line);
        }

        match (result, cleanup_res) {
            (Ok(v), Ok(())) => Ok(v),
            (Err(t), _) => Err(t),
            (Ok(_), Err(t)) => Err(t),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call_closure(
        &mut self,
        params: &[String],
        body: &[Stmt],
        captures: &HashMap<String, Value>,
        capture_cells: &HashMap<String, usize>,
        args: Vec<Value>,
        arg_bytes: Vec<usize>,
        total_arg_bytes: usize,
        line: usize,
    ) -> Result<Value, VmTrap> {
        if self.call_depth >= MAX_CALL_DEPTH {
            self.release_mem(total_arg_bytes);
            return Err(VmTrap {
                exit_code: TRAP_STACK_OVERFLOW,
                code: "E_VM_STACK_OVERFLOW",
                line,
                message: "클로저 호출 스택 깊이 한도를 초과했습니다.".to_string(),
            });
        }
        let captures_bytes = map_env_bytes(captures);
        if let Err(t) = self.reserve_mem(captures_bytes, line) {
            self.release_mem(total_arg_bytes);
            return Err(t);
        }
        self.call_depth += 1;
        let mut env = EnvFrame {
            vars: captures.clone(),
            ref_cells: capture_cells.clone(),
            owned_cells: Vec::new(),
            bytes: captures_bytes,
        };

        let mut arg_iter = args.into_iter().zip(arg_bytes);
        let mut remaining_arg_bytes = total_arg_bytes;
        for p in params {
            let (val, vb) = arg_iter.next().unwrap_or((Value::Int(0), 0));
            if vb > 0 {
                self.release_mem(vb);
                remaining_arg_bytes = remaining_arg_bytes.saturating_sub(vb);
            }
            if let Err(t) = self.env_set(&mut env, p.clone(), val, line) {
                drop(arg_iter);
                if remaining_arg_bytes > 0 {
                    self.release_mem(remaining_arg_bytes);
                }
                self.release_mem(env.bytes);
                self.call_depth -= 1;
                return Err(t);
            }
        }
        drop(arg_iter);
        if remaining_arg_bytes > 0 {
            self.release_mem(remaining_arg_bytes);
        }

        let mut defers = Vec::new();
        let mut owned = Vec::new();
        let mut result: Result<Value, VmTrap> = Ok(Value::Int(0));

        for (idx, s) in body.iter().enumerate() {
            if idx + 1 == body.len() {
                if let Stmt::ExprStmt { expr, span } = s {
                    result = self.tick(span.line).and_then(|_| self.eval_expr(expr, &mut env));
                    break;
                }
            }
            match self.exec_stmt(s, &mut env, &mut defers, &mut owned) {
                Ok(Flow::Return(v)) => {
                    result = Ok(v);
                    break;
                }
                Ok(Flow::None) => {}
                Ok(Flow::Break | Flow::Continue) => break,
                Err(t) => {
                    result = Err(t);
                    break;
                }
            }
        }

        // 클로저 블록 종료 시 `defer`(LIFO) 및 `let own` 해제를 누락 없이 실행한다.
        let cleanup_res = self.run_scope_cleanup(&mut env, defers, owned);
        self.release_mem(env.bytes);
        self.call_depth -= 1;

        match (result, cleanup_res) {
            (Ok(v), Ok(())) => Ok(v),
            (Err(t), _) => Err(t),
            (Ok(_), Err(t)) => Err(t),
        }
    }

    fn call_builtin(&mut self, name: &str, args: Vec<Value>, line: usize) -> Result<Value, VmTrap> {
        let a0 = args.first().map(Value::as_i64).unwrap_or(0);
        let a1 = args.get(1).map(Value::as_i64).unwrap_or(0);
        let a2 = args.get(2).map(Value::as_i64).unwrap_or(0);

        match name {
            // I/O
            "print_i64" | "print_i32" => {
                self.push_stdout(&format!("{}\n", a0));
                Ok(Value::Int(0))
            }
            "print_f64" => {
                let f = args.first().map(Value::as_f64).unwrap_or(0.0);
                self.push_stdout(&format!("{:.6}\n", f));
                Ok(Value::Int(0))
            }
            "print_str" | "println" => {
                if let Some(Value::Str(s)) = args.first() {
                    self.push_stdout(s);
                    if name == "println" {
                        self.push_stdout("\n");
                    }
                } else {
                    self.push_stdout(&format!("{}\n", a0));
                }
                Ok(Value::Int(0))
            }
            "__sn_fmt_cat" => {
                let s0 = match args.first() {
                    Some(Value::Str(s)) => s.as_str(),
                    _ => "",
                };
                let s1 = match args.get(1) {
                    Some(Value::Str(s)) => s.as_str(),
                    _ => "",
                };
                let mut out = String::with_capacity(s0.len() + s1.len());
                out.push_str(s0);
                out.push_str(s1);
                Ok(Value::Str(out))
            }
            "__sn_fmt_val" => {
                let spec = match args.get(1) {
                    Some(Value::Str(s)) => s.as_str(),
                    _ => "",
                };
                let v0 = args.first().cloned().unwrap_or(Value::Int(0));
                let rendered = self.format_display_val(&v0, spec, line)?;
                Ok(Value::Str(rendered))
            }
            "assert" => {
                let ok = args.first().map(Value::as_bool).unwrap_or(false);
                if !ok {
                    return Err(VmTrap {
                        exit_code: TRAP_ASSERT,
                        code: "E_VM_ASSERT",
                        line,
                        message: format!("{}행의 `assert(...)` 조건이 거짓입니다.", line),
                    });
                }
                Ok(Value::Int(0))
            }
            // Sanitize
            "sanitize_i32" => Ok(Value::Int(a0.clamp(a1, a2))),
            // Math & Bitwise
            "abs" => Ok(Value::Int(a0.wrapping_abs())),
            "min" => Ok(Value::Int(a0.min(a1))),
            "max" => Ok(Value::Int(a0.max(a1))),
            "clamp" => Ok(Value::Int(a0.clamp(a1, a2))),
            "bit_and" => Ok(Value::Int(a0 & a1)),
            "bit_or" => Ok(Value::Int(a0 | a1)),
            "bit_xor" => Ok(Value::Int(a0 ^ a1)),
            "shl" => Ok(Value::Int(a0.wrapping_shl((a1 & 63) as u32))),
            "shr" => Ok(Value::Int(((a0 as u64).wrapping_shr((a1 & 63) as u32)) as i64)),
            "sar" => Ok(Value::Int(a0.wrapping_shr((a1 & 63) as u32))),
            // IEEE-754 f64 (stored as bit-exact i64 or Value::Float)
            "f64_from_i64" => Ok(Value::Float(a0 as f64)),
            "f64_to_i64" => Ok(Value::Int(args.first().map(Value::as_f64).unwrap_or(0.0) as i64)),
            "f64_add" => Ok(Value::Float(
                args.first().map(Value::as_f64).unwrap_or(0.0)
                    + args.get(1).map(Value::as_f64).unwrap_or(0.0),
            )),
            "f64_sub" => Ok(Value::Float(
                args.first().map(Value::as_f64).unwrap_or(0.0)
                    - args.get(1).map(Value::as_f64).unwrap_or(0.0),
            )),
            "f64_mul" => Ok(Value::Float(
                args.first().map(Value::as_f64).unwrap_or(0.0)
                    * args.get(1).map(Value::as_f64).unwrap_or(0.0),
            )),
            "f64_div" => Ok(Value::Float(
                args.first().map(Value::as_f64).unwrap_or(0.0)
                    / args.get(1).map(Value::as_f64).unwrap_or(1.0),
            )),
            "f64_sqrt" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).sqrt())),
            "f64_fma" => {
                let x = args.first().map(Value::as_f64).unwrap_or(0.0);
                let y = args.get(1).map(Value::as_f64).unwrap_or(0.0);
                let z = args.get(2).map(Value::as_f64).unwrap_or(0.0);
                Ok(Value::Float(x.mul_add(y, z)))
            }
            "f64_fnma" => {
                let x = args.first().map(Value::as_f64).unwrap_or(0.0);
                let y = args.get(1).map(Value::as_f64).unwrap_or(0.0);
                let z = args.get(2).map(Value::as_f64).unwrap_or(0.0);
                Ok(Value::Float((-x).mul_add(y, z)))
            }
            "f64_abs" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).abs())),
            "f64_neg" => Ok(Value::Float(-args.first().map(Value::as_f64).unwrap_or(0.0))),
            "f64_eq" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0) == args.get(1).map(Value::as_f64).unwrap_or(0.0)))),
            "f64_lt" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0) < args.get(1).map(Value::as_f64).unwrap_or(0.0)))),
            "f64_le" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0) <= args.get(1).map(Value::as_f64).unwrap_or(0.0)))),
            "f64_gt" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0) > args.get(1).map(Value::as_f64).unwrap_or(0.0)))),
            "f64_ge" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0) >= args.get(1).map(Value::as_f64).unwrap_or(0.0)))),
            "f64_sin" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).sin())),
            "f64_cos" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).cos())),
            "f64_tan" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).tan())),
            "f64_atan" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).atan())),
            "f64_atan2" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).atan2(args.get(1).map(Value::as_f64).unwrap_or(1.0)))),
            "f64_asin" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).asin())),
            "f64_acos" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).acos())),
            "f64_exp" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).exp())),
            "f64_log" | "f64_ln" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(1.0).ln())),
            "f64_pow" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).powf(args.get(1).map(Value::as_f64).unwrap_or(1.0)))),
            "f64_floor" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).floor())),
            "f64_ceil" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).ceil())),
            "f64_round" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).round())),
            "f64_hypot" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).hypot(args.get(1).map(Value::as_f64).unwrap_or(0.0)))),
            "f64_sinh" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).sinh())),
            "f64_cosh" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).cosh())),
            "f64_tanh" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).tanh())),
            "f64_is_nan" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0).is_nan()))),
            "f64_is_inf" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0).is_infinite()))),
            "f64_is_finite" => Ok(Value::Int(i64::from(args.first().map(Value::as_f64).unwrap_or(0.0).is_finite()))),
            "f64_copysign" => Ok(Value::Float(args.first().map(Value::as_f64).unwrap_or(0.0).copysign(args.get(1).map(Value::as_f64).unwrap_or(1.0)))),
            "f64_to_bits" => Ok(Value::Int(args.first().map(Value::as_f64).unwrap_or(0.0).to_bits() as i64)),
            "f64_from_bits" => Ok(Value::Float(f64::from_bits(a0 as u64))),
            "str_len" => {
                let n = match args.first() { Some(Value::Str(s)) => s.len() as i64, _ => 0 };
                Ok(Value::Int(n))
            }
            "str_eq" => {
                let eq = match (args.first(), args.get(1)) {
                    (Some(Value::Str(a)), Some(Value::Str(b))) => a == b,
                    _ => a0 == a1,
                };
                Ok(Value::Int(i64::from(eq)))
            }
            // Generational Quarantined Heap
            "mem_alloc" => {
                let sz = if a0 <= 0 {
                    0usize
                } else {
                    usize::try_from(a0).map_err(|_| self.oom_trap(line))?
                };
                let ptr = self.heap_alloc(sz, line, None)?;
                Ok(Value::Int(ptr))
            }
            "mem_free" => {
                self.heap_free_ptr(a0, line)?;
                Ok(Value::Int(0))
            }
            "mem_freeze_ro" => {
                let (slot, _) = self.resolve_slot(a0, 0, 1, false, line)?;
                self.heap[slot].readonly = true;
                Ok(Value::Int(0))
            }
            "const_table" => {
                let cnt = usize::try_from(a0).unwrap_or(0).min(16_384);
                let sz = cnt.saturating_mul(8).max(MIN_HEAP_BLOCK_BYTES);
                let ptr = self.heap_alloc(sz, line, None)?;
                let (slot, _) = self.resolve_slot(ptr, 0, sz, true, line)?;
                let target = args.get(1).cloned().unwrap_or(Value::Int(0));
                for idx in 0..cnt {
                    let v = match &target {
                        Value::FnRef(fname) => self.call_function(
                            fname,
                            vec![Value::Int(idx as i64)],
                            vec![0],
                            0,
                            line,
                        )?,
                        Value::Closure { params, body, captures, capture_cells } => self.call_closure(
                            params,
                            body,
                            captures,
                            capture_cells,
                            vec![Value::Int(idx as i64)],
                            vec![0],
                            0,
                            line,
                        )?,
                        _ => Value::Int(0),
                    };
                    let bits = match v {
                        Value::Float(f) => f.to_bits() as i64,
                        other => other.as_i64(),
                    };
                    let off = idx * 8;
                    self.heap[slot].data[off..off + 8].copy_from_slice(&bits.to_le_bytes());
                }
                self.heap[slot].readonly = true;
                Ok(Value::Int(ptr))
            }
            "resume" => {
                let val = args.get(1).cloned().unwrap_or(Value::Int(0));
                if let Some(slot) = self.resume_slots.last_mut() {
                    *slot = Some(val);
                }
                Ok(Value::Int(0))
            }
            "abort" => {
                let val = args.first().cloned().unwrap_or(Value::Int(0));
                self.abort_value = Some(val);
                Err(VmTrap {
                    exit_code: TRAP_EFFECT_ABORT_INTERNAL,
                    code: "E_VM_EFF_ABORT",
                    line,
                    message: String::new(),
                })
            }
            "move" => Ok(args.into_iter().next().unwrap_or(Value::Int(0))),
            "drop" => {
                if a0 >= HEAP_BASE_ADDR {
                    self.heap_free_ptr(a0, line)?;
                }
                Ok(Value::Int(0))
            }
            "svc_fs_read" if args.len() >= 4 => {
                let dst_ptr = a2;
                let cap = usize::try_from(args.get(3).map(Value::as_i64).unwrap_or(0)).unwrap_or(0);
                let s_val = match self.v55.try_call("svc_fs_read", &args[..2], line, &mut self.live_bytes) {
                    Some(Ok(Value::Str(s))) => s,
                    Some(Err(t)) => return Err(t),
                    _ => String::new(),
                };
                let n = s_val.len().min(cap);
                if n > 0 {
                    let (slot, off) = self.resolve_slot(dst_ptr, 0, n, true, line)?;
                    self.heap[slot].data[off..off + n].copy_from_slice(&s_val.as_bytes()[..n]);
                }
                Ok(Value::Int(n as i64))
            }
            "mem_set_i64" => {
                let byte_off = self.checked_scaled_offset(a1, 8, line)?;
                let (slot, off) = self.resolve_slot(a0, byte_off, 8, true, line)?;
                self.heap[slot].data[off..off + 8].copy_from_slice(&a2.to_le_bytes());
                Ok(Value::Int(0))
            }
            "mem_get_i64" => {
                let byte_off = self.checked_scaled_offset(a1, 8, line)?;
                let (slot, off) = self.resolve_slot(a0, byte_off, 8, false, line)?;
                let mut buf = [0u8; 8];
                buf.copy_from_slice(&self.heap[slot].data[off..off + 8]);
                Ok(Value::Int(i64::from_le_bytes(buf)))
            }
            "mem_set_u8" => {
                let (slot, off) = self.resolve_slot(a0, a1, 1, true, line)?;
                self.heap[slot].data[off] = (a2 & 0xFF) as u8;
                Ok(Value::Int(0))
            }
            "mem_get_u8" => {
                let (slot, off) = self.resolve_slot(a0, a1, 1, false, line)?;
                Ok(Value::Int(self.heap[slot].data[off] as i64))
            }
            "mem_set_f64" => {
                let byte_off = self.checked_scaled_offset(a1, 8, line)?;
                let (slot, off) = self.resolve_slot(a0, byte_off, 8, true, line)?;
                let bits = args.get(2).map(Value::as_f64).unwrap_or(0.0).to_bits();
                self.heap[slot].data[off..off + 8].copy_from_slice(&bits.to_le_bytes());
                Ok(Value::Int(0))
            }
            "mem_get_f64" => {
                let byte_off = self.checked_scaled_offset(a1, 8, line)?;
                let (slot, off) = self.resolve_slot(a0, byte_off, 8, false, line)?;
                let mut buf = [0u8; 8];
                buf.copy_from_slice(&self.heap[slot].data[off..off + 8]);
                Ok(Value::Float(f64::from_bits(u64::from_le_bytes(buf))))
            }
            // OWN-ISLAND Tier 2 + Tier 4
            "island_new" => {
                if self.islands.len() >= MAX_ALLOC_SLOTS {
                    return Err(self.oom_trap(line));
                }
                self.reserve_mem(ISLAND_META_BYTES, line)?;
                let id = self.next_island_id;
                self.next_island_id += 1;
                self.islands.insert(
                    id,
                    IslandState {
                        id,
                        frozen: false,
                        refcount: 1,
                        dropped: false,
                        bytes_used: 0,
                        meta_bytes: ISLAND_META_BYTES,
                        blocks: Vec::new(),
                    },
                );
                Ok(Value::Int(id))
            }
            "island_alloc" => {
                let sz = if a1 <= MIN_HEAP_BLOCK_BYTES as i64 {
                    MIN_HEAP_BLOCK_BYTES
                } else {
                    usize::try_from(a1).map_err(|_| self.oom_trap(line))?
                };
                let (frozen, dropped) = match self.islands.get(&a0) {
                    Some(isl) => (isl.frozen, isl.dropped),
                    None => return Ok(Value::Int(0)),
                };
                if frozen || dropped {
                    return Ok(Value::Int(0));
                }
                let ptr = self.heap_alloc(sz, line, Some(a0))?;
                let slot_idx = usize::try_from((ptr - HEAP_BASE_ADDR) / HEAP_SLOT_STRIDE)
                    .map_err(|_| self.oom_trap(line))?;
                if let Some(isl) = self.islands.get_mut(&a0) {
                    isl.bytes_used = isl.bytes_used.saturating_add(sz);
                    isl.blocks.push(slot_idx);
                    self.island_bytes_total = self.island_bytes_total.saturating_add(sz);
                }
                Ok(Value::Int(ptr))
            }
            "freeze" | "island_freeze" => {
                if let Some(isl) = self.islands.get_mut(&a0) {
                    isl.frozen = true;
                }
                Ok(Value::Int(0))
            }
            "island_share_clone" => {
                if let Some(isl) = self.islands.get_mut(&a0) {
                    if isl.frozen && !isl.dropped {
                        isl.refcount += 1;
                        return Ok(Value::Int(isl.id));
                    }
                }
                Ok(Value::Int(0))
            }
            "island_share_release" | "island_drop" => {
                let mut to_free = Vec::new();
                let mut meta_to_release = 0usize;
                let mut remaining_rc = 0i64;
                let mut remove_island = false;
                if let Some(isl) = self.islands.get_mut(&a0) {
                    if !isl.dropped {
                        if name == "island_drop" {
                            isl.refcount = 0;
                        } else {
                            isl.refcount -= 1;
                        }
                        remaining_rc = isl.refcount.max(0);
                        if isl.refcount <= 0 {
                            isl.dropped = true;
                            remove_island = true;
                            meta_to_release = isl.meta_bytes;
                            isl.meta_bytes = 0;
                            to_free = std::mem::take(&mut isl.blocks);
                        }
                    }
                }
                if remove_island {
                    self.islands.remove(&a0);
                }
                self.release_mem(meta_to_release);
                for slot in to_free {
                    if let Some(blk) = self.heap.get_mut(slot) {
                        if !blk.freed {
                            let freed_len = blk.data.len();
                            blk.data = Vec::new();
                            blk.freed = true;
                            blk.free_line = line;
                            self.release_mem(freed_len);
                            self.frees += 1;
                        }
                    }
                }
                Ok(Value::Int(remaining_rc))
            }
            "island_stats_bytes" => {
                Ok(Value::Int(self.islands.get(&a0).map_or(0, |i| i.bytes_used as i64)))
            }
            // OWN-ISLAND Tier 3 Side-Bitmap Micro-GC (`cslab_*`)
            "cslab_new" => {
                if self.cslabs.len() >= MAX_ALLOC_SLOTS {
                    return Err(self.oom_trap(line));
                }
                let cap = usize::try_from(a0.clamp(1, MAX_CSLAB_CAP))
                    .map_err(|_| self.oom_trap(line))?;
                let obj_size = usize::try_from(a1.clamp(MIN_CSLAB_OBJ_SIZE, MAX_CSLAB_OBJ_SIZE))
                    .map_err(|_| self.oom_trap(line))?;
                let meta_bytes =
                    CSLAB_BASE_BYTES.saturating_add(cap.saturating_mul(CSLAB_SLOT_META_BYTES));
                self.reserve_mem(meta_bytes, line)?;
                let id = self.next_cslab_id;
                self.next_cslab_id += 1;
                self.cslabs.insert(
                    id,
                    CslabState {
                        obj_size,
                        meta_bytes,
                        slots: vec![None; cap],
                        pins: vec![0; cap],
                        freed: false,
                    },
                );
                Ok(Value::Int(id))
            }
            "cslab_alloc" => {
                let (obj_size, free_idx) = match self.cslabs.get(&a0) {
                    Some(sl) if !sl.freed => {
                        let idx = sl.slots.iter().position(|s| s.is_none());
                        (sl.obj_size, idx)
                    }
                    _ => return Ok(Value::Int(-1)),
                };
                let Some(idx) = free_idx else {
                    return Ok(Value::Int(-1));
                };
                let ptr = self.heap_alloc(obj_size, line, Some(-a0))?;
                let heap_slot = usize::try_from((ptr - HEAP_BASE_ADDR) / HEAP_SLOT_STRIDE)
                    .map_err(|_| self.oom_trap(line))?;
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    sl.slots[idx] = Some(heap_slot);
                    sl.pins[idx] = 0;
                }
                Ok(Value::Int(idx as i64))
            }
            "cslab_pin" => {
                let Ok(idx) = usize::try_from(a1) else {
                    return Ok(Value::Int(0));
                };
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    if idx < sl.pins.len() && sl.slots[idx].is_some() {
                        sl.pins[idx] = sl.pins[idx].saturating_add(1);
                        return Ok(Value::Int(sl.pins[idx] as i64));
                    }
                }
                Ok(Value::Int(0))
            }
            "cslab_unpin" => {
                let Ok(idx) = usize::try_from(a1) else {
                    return Ok(Value::Int(0));
                };
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    if idx < sl.pins.len() && sl.pins[idx] > 0 {
                        sl.pins[idx] -= 1;
                        return Ok(Value::Int(sl.pins[idx] as i64));
                    }
                }
                Ok(Value::Int(0))
            }
            "cslab_get_ptr" => {
                let Ok(idx) = usize::try_from(a1) else {
                    return Ok(Value::Int(0));
                };
                if let Some(sl) = self.cslabs.get(&a0) {
                    if let Some(Some(heap_slot)) = sl.slots.get(idx) {
                        if let Some(blk) = self.heap.get(*heap_slot) {
                            if !blk.freed {
                                return Ok(Value::Int(blk.base));
                            }
                        }
                    }
                }
                Ok(Value::Int(0))
            }
            "cslab_collect_full" => {
                let mut swept = 0i64;
                let mut to_free = Vec::new();
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    for i in 0..sl.slots.len() {
                        if sl.slots[i].is_some() && sl.pins[i] == 0 {
                            if let Some(hs) = sl.slots[i].take() {
                                to_free.push(hs);
                                swept += 1;
                            }
                        }
                    }
                }
                for hs in to_free {
                    if let Some(blk) = self.heap.get_mut(hs) {
                        if !blk.freed {
                            let freed_len = blk.data.len();
                            blk.data = Vec::new();
                            blk.freed = true;
                            blk.free_line = line;
                            self.release_mem(freed_len);
                            self.frees += 1;
                        }
                    }
                }
                Ok(Value::Int(swept))
            }
            "cslab_live_count" => {
                let cnt = self
                    .cslabs
                    .get(&a0)
                    .map_or(0, |sl| sl.slots.iter().filter(|s| s.is_some()).count() as i64);
                Ok(Value::Int(cnt))
            }
            "cslab_free" => {
                let mut to_free = Vec::new();
                let mut meta_to_release = 0usize;
                if let Some(mut sl) = self.cslabs.remove(&a0) {
                    if !sl.freed {
                        sl.freed = true;
                        meta_to_release = sl.meta_bytes;
                        sl.meta_bytes = 0;
                        for s in &mut sl.slots {
                            if let Some(hs) = s.take() {
                                to_free.push(hs);
                            }
                        }
                    }
                }
                self.release_mem(meta_to_release);
                for hs in to_free {
                    if let Some(blk) = self.heap.get_mut(hs) {
                        if !blk.freed {
                            let freed_len = blk.data.len();
                            blk.data = Vec::new();
                            blk.freed = true;
                            blk.free_line = line;
                            self.release_mem(freed_len);
                            self.frees += 1;
                        }
                    }
                }
                Ok(Value::Int(0))
            }
            // Indirect function pointer callbacks (`fn_addr` + `dll_call*`)
            "fn_addr" => Ok(args.into_iter().next().unwrap_or(Value::Int(0))),
            "dll_call0" | "dll_call1" | "dll_call2" | "dll_call3" | "dll_call4" | "dll_call5"
            | "dll_call6" => {
                let mut it = args.into_iter();
                let target = it.next().unwrap_or(Value::Int(0));
                let call_args: Vec<Value> = it.collect();
                let per_arg_bytes = vec![0usize; call_args.len()];
                match target {
                    Value::FnRef(fname) => self.call_function(
                        &fname,
                        call_args,
                        per_arg_bytes,
                        0,
                        line,
                    ),
                    Value::Closure { params, body, captures, capture_cells } => self.call_closure(
                        &params,
                        &body,
                        &captures,
                        &capture_cells,
                        call_args,
                        per_arg_bytes,
                        0,
                        line,
                    ),
                    _ => Err(VmTrap {
                        exit_code: TRAP_EFFECT_DENIED,
                        code: "E_VM_EFFECT_DENIED",
                        line,
                        message: "브라우저 WASM 샌드박스에서는 외부 DLL 심볼 호출이 차단됩니다.".to_string(),
                    }),
                }
            }
            "dll_open" | "dll_sym" | "proc_run" => Err(VmTrap {
                exit_code: TRAP_EFFECT_DENIED,
                code: "E_VM_EFFECT_DENIED",
                line,
                message: format!("브라우저 WASM 샌드박스에서는 OS FFI/셸 호출 `{}`가 차단됩니다.", name),
            }),
            _ => {
                if let Some(res) = self.v55.try_call(name, &args, line, &mut self.live_bytes) {
                    return res;
                }
                Err(VmTrap {
                    exit_code: 1,
                    code: "E_VM_UNKNOWN_BUILTIN",
                    line,
                    message: format!("지원되지 않는 내장 함수 `{}`입니다.", name),
                })
            }
        }
    }

    fn record_witness(&mut self, kind: &'static str, expr: &Expr, env: &mut EnvFrame) {
        let (counterexample, bound) = match expr {
            Expr::Binary { left, right, .. } => {
                let lv = self.eval_expr(left, env).map(|v| v.as_i64()).unwrap_or(0);
                let rv = self.eval_expr(right, env).map(|v| v.as_i64()).unwrap_or(0);
                (lv, rv)
            }
            _ => (0, 0),
        };
        let mut names: Vec<&String> = env.vars.keys().collect();
        names.sort();
        let mut known_facts = Vec::new();
        for k in names.into_iter().take(16) {
            match env.vars.get(k) {
                Some(Value::Int(v)) => known_facts.push(format!("{} == {}", k, v)),
                Some(Value::Bool(b)) => known_facts.push(format!("{} == {}", k, b)),
                _ => {}
            }
        }
        self.smt_witness = Some(SmtWitness {
            kind,
            line: expr.span().line,
            counterexample,
            bound,
            known_facts,
        });
    }

    fn format_display_val(&mut self, val: &Value, spec: &str, line: usize) -> Result<String, VmTrap> {
        Ok(match val {
            Value::Str(s) => s.clone(),
            Value::Bool(v) => String::from(if *v { "true" } else { "false" }),
            Value::Float(f) => crate::v8_compat::fmt_f64_compact(*f, spec),
            Value::Int(v) => {
                if spec == "x" {
                    crate::v8_compat::fmt_hex_compact(*v as u64)
                } else if spec == "b" {
                    String::from(if *v != 0 { "true" } else { "false" })
                } else if spec.starts_with('.') {
                    crate::v8_compat::fmt_f64_compact(*v as f64, spec)
                } else {
                    v.to_string()
                }
            }
            Value::Struct { name, .. } => {
                for cand in ["fmt", "display", "to_str"] {
                    let mname = format!("{}::{}", name, cand);
                    if self.functions.contains_key(&mname) {
                        let vb = val.heap_bytes();
                        self.reserve_mem(vb, line)?;
                        let res = self.call_function(&mname, vec![val.clone()], vec![vb], vb, line)?;
                        if let Value::Str(s) = res {
                            return Ok(s);
                        }
                        return self.format_display_val(&res, "", line);
                    }
                }
                if name == "F128" {
                    if let Some((hi, lo)) = crate::builtins_v55::f128_extract(val) {
                        return Ok(crate::builtins_v55::f128_format(hi, lo));
                    }
                }
                name.clone()
            }
            Value::Tuple(items) => {
                let mut parts = Vec::with_capacity(items.len());
                for it in items {
                    parts.push(self.format_display_val(it, "", line)?);
                }
                format!("({})", parts.join(", "))
            }
            Value::Array(items) => {
                let mut parts = Vec::with_capacity(items.len());
                for it in items {
                    parts.push(self.format_display_val(it, "", line)?);
                }
                format!("[{}]", parts.join(", "))
            }
            Value::Ref(cid) => {
                if let Some(inner) = self.ref_cells.get(*cid).cloned() {
                    return self.format_display_val(&inner, spec, line);
                }
                String::from("0")
            }
            _ => String::from("0"),
        })
    }
}

fn collect_mutated_vars_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Stmt::Assign { name, value, .. } => {
                out.insert(name.clone());
                collect_mutated_vars_expr(value, out);
            }
            Stmt::FieldAssign { obj, value, .. } => {
                out.insert(obj.clone());
                collect_mutated_vars_expr(value, out);
            }
            Stmt::IndexAssign { obj, index, value, .. } => {
                out.insert(obj.clone());
                collect_mutated_vars_expr(index, out);
                collect_mutated_vars_expr(value, out);
            }
            Stmt::Let { value, .. } | Stmt::LetTuple { value, .. } | Stmt::ExprStmt { expr: value, .. } => {
                collect_mutated_vars_expr(value, out);
            }
            Stmt::Return { value: Some(v), .. } => collect_mutated_vars_expr(v, out),
            Stmt::If { cond, then_body, else_body, .. } => {
                collect_mutated_vars_expr(cond, out);
                collect_mutated_vars_stmts(then_body, out);
                collect_mutated_vars_stmts(else_body, out);
            }
            Stmt::While { cond, body, .. } => {
                collect_mutated_vars_expr(cond, out);
                collect_mutated_vars_stmts(body, out);
            }
            Stmt::For { body, .. }
            | Stmt::ForIn { body, .. }
            | Stmt::Loop { body, .. }
            | Stmt::Region { body, .. }
            | Stmt::Unsafe { body, .. }
            | Stmt::Defer { body, .. } => collect_mutated_vars_stmts(body, out),
            Stmt::Match { subject, arms, .. } => {
                collect_mutated_vars_expr(subject, out);
                for a in arms {
                    collect_mutated_vars_stmts(&a.body, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_mutated_vars_expr(expr: &Expr, out: &mut HashSet<String>) {
    match expr {
        Expr::IfExpr { cond, then_branch, else_branch, .. } => {
            collect_mutated_vars_expr(cond, out);
            collect_mutated_vars_stmts(then_branch, out);
            collect_mutated_vars_stmts(else_branch, out);
        }
        Expr::MatchExpr { subject, arms, .. } => {
            collect_mutated_vars_expr(subject, out);
            for a in arms {
                collect_mutated_vars_stmts(&a.body, out);
            }
        }
        Expr::Closure { body, .. } => collect_mutated_vars_stmts(body, out),
        Expr::Binary { left, right, .. } => {
            collect_mutated_vars_expr(left, out);
            collect_mutated_vars_expr(right, out);
        }
        Expr::Call { args, .. } | Expr::ArrayLit { items: args, .. } | Expr::TupleLit { items: args, .. } => {
            for a in args { collect_mutated_vars_expr(a, out); }
        }
        Expr::CallExpr { callee, args, .. } => {
            if let Expr::Field { obj, .. } = callee.as_ref() {
                if let Expr::Ident { name, .. } = obj.as_ref() {
                    out.insert(name.clone());
                }
            }
            collect_mutated_vars_expr(callee, out);
            for a in args { collect_mutated_vars_expr(a, out); }
        }
        _ => {}
    }
}
