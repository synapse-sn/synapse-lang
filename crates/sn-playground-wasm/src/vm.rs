//! 샌드박스 바이트코드/AST VM 실행기 (세대 격리 힙 · OWN-ISLAND · TCO · 클로저 · 계약 런타임 검증)

use std::collections::{HashMap, HashSet};

use crate::ast::*;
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
}

impl Value {
    pub fn as_i64(&self) -> i64 {
        match self {
            Value::Int(v) => *v,
            Value::Float(f) => f.to_bits() as i64,
            Value::Bool(b) => if *b { 1 } else { 0 },
            _ => 0,
        }
    }

    pub fn as_f64(&self) -> f64 {
        match self {
            Value::Float(f) => *f,
            Value::Int(v) => f64::from_bits(*v as u64),
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            _ => 0.0,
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
}

#[derive(Debug, Clone)]
struct HeapBlock {
    base: i64,
    data: Vec<u8>,
    freed: bool,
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
    blocks: Vec<usize>,
}

#[derive(Debug, Clone)]
struct CslabState {
    obj_size: usize,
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
pub struct VmOutcome {
    pub exit_code: i32,
    pub return_value: i64,
    pub stdout: String,
    pub trap: Option<VmTrap>,
    pub stats: VmStats,
}

enum Flow {
    None,
    Return(Value),
    Break,
    Continue,
}

pub struct SandboxVm<'a> {
    functions: HashMap<String, &'a FnDecl>,
    externs: HashSet<String>,
    consts: HashMap<String, Value>,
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
        }
    }

    pub fn run(mut self, prog: &'a Program, leak_fail: bool) -> VmOutcome {
        // Evaluate top-level constants
        let empty_env = HashMap::new();
        for c in &prog.consts {
            match self.eval_expr(&c.value, &empty_env) {
                Ok(v) => {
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

        match self.call_function("main", Vec::new(), 1) {
            Ok(ret) => {
                let leak_info = if leak_fail {
                    let live_plain: Vec<(usize, usize)> = self
                        .heap
                        .iter()
                        .filter(|b| !b.freed && b.island_id.is_none())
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
            stats: VmStats {
                steps: self.steps,
                allocs: self.allocs,
                frees: self.frees,
                live_blocks,
                island_bytes: self.island_bytes_total,
            },
        }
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
        if self.heap.len() >= MAX_ALLOC_SLOTS || self.live_bytes + size > DEFAULT_MAX_MEM_BYTES {
            return Err(VmTrap {
                exit_code: TRAP_OOM,
                code: "E_VM_OOM",
                line,
                message: format!(
                    "샌드박스 힙 메모리 상한({} MB)을 초과했습니다.",
                    DEFAULT_MAX_MEM_BYTES / (1024 * 1024)
                ),
            });
        }
        let alloc_sz = size.max(8);
        if alloc_sz as i64 >= HEAP_SLOT_STRIDE {
            return Err(VmTrap {
                exit_code: TRAP_OOM,
                code: "E_VM_OOM",
                line,
                message: "단일 블록 최대 할당 크기(1 MB)를 초과했습니다.".to_string(),
            });
        }
        let slot_idx = self.heap.len();
        let base = HEAP_BASE_ADDR + (slot_idx as i64) * HEAP_SLOT_STRIDE;
        self.heap.push(HeapBlock {
            base,
            data: vec![0u8; alloc_sz],
            freed: false,
            alloc_line: line,
            free_line: 0,
            island_id,
        });
        self.live_bytes += alloc_sz;
        self.allocs += 1;
        Ok(base)
    }

    fn resolve_slot(&self, addr: i64, byte_off: i64, width: usize, line: usize) -> Result<(usize, usize), VmTrap> {
        let eff_addr = addr.wrapping_add(byte_off);
        if eff_addr < HEAP_BASE_ADDR {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!("유효하지 않은 포인터 주소(0x{:X}) 접근이 차단되었습니다.", eff_addr),
            });
        }
        let rel = eff_addr - HEAP_BASE_ADDR;
        let slot_idx = (rel / HEAP_SLOT_STRIDE) as usize;
        let inner_off = (rel % HEAP_SLOT_STRIDE) as usize;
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
        if inner_off + width > block.data.len() {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!(
                    "버퍼 경계 초과(OOB): 할당 크기 {}B, 접근 범위 [{}..{})",
                    block.data.len(),
                    inner_off,
                    inner_off + width
                ),
            });
        }
        Ok((slot_idx, inner_off))
    }

    fn heap_free_ptr(&mut self, addr: i64, line: usize) -> Result<(), VmTrap> {
        if addr == 0 {
            return Ok(());
        }
        if addr < HEAP_BASE_ADDR || (addr - HEAP_BASE_ADDR) % HEAP_SLOT_STRIDE != 0 {
            return Err(VmTrap {
                exit_code: TRAP_OOB,
                code: "E_VM_OOB",
                line,
                message: format!("유효하지 않은 힙 베이스 포인터(0x{:X}) 해제 시도입니다.", addr),
            });
        }
        let slot_idx = ((addr - HEAP_BASE_ADDR) / HEAP_SLOT_STRIDE) as usize;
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
        block.freed = true;
        block.free_line = line;
        self.live_bytes = self.live_bytes.saturating_sub(block.data.len());
        self.frees += 1;
        Ok(())
    }

    fn call_function(&mut self, name: &str, mut args: Vec<Value>, call_line: usize) -> Result<Value, VmTrap> {
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(VmTrap {
                exit_code: TRAP_STACK_OVERFLOW,
                code: "E_VM_STACK_OVERFLOW",
                line: call_line,
                message: format!("호출 스택 깊이 한도({})를 초과했습니다.", MAX_CALL_DEPTH),
            });
        }
        let func = *self.functions.get(name).ok_or_else(|| VmTrap {
            exit_code: 1,
            code: "E_VM_UNKNOWN_FN",
            line: call_line,
            message: format!("정의되지 않은 함수 `{}` 호출입니다.", name),
        })?;

        self.call_depth += 1;

        // O(1) self-tail-call optimization loop
        let final_result = loop {
            self.tick(func.span.line)?;
            let mut env = self.consts.clone();
            for (idx, param) in func.params.iter().enumerate() {
                let val = args.get(idx).cloned().unwrap_or(Value::Int(0));
                env.insert(param.name.clone(), val);
            }

            // Runtime `requires` contract check
            for req in &func.requires {
                let ok = self.eval_expr(req, &env)?.as_bool();
                if !ok {
                    self.call_depth -= 1;
                    return Err(VmTrap {
                        exit_code: TRAP_CONTRACT,
                        code: "E_VM_CONTRACT_REQ",
                        line: req.span().line,
                        message: format!("함수 `{}`의 `requires` 사전조건 계약이 위반되었습니다.", func.name),
                    });
                }
            }

            let mut defers: Vec<Vec<Stmt>> = Vec::new();
            let mut owned_ptrs: Vec<(String, usize)> = Vec::new();
            let mut tail_next: Option<Vec<Value>> = None;
            let mut ret_val = Value::Int(0);

            // Detect direct self tail-call in the last executed return
            match self.exec_block_with_tco(
                &func.body,
                &func.name,
                &mut env,
                &mut defers,
                &mut owned_ptrs,
                &mut tail_next,
            ) {
                Ok(Flow::Return(v)) => ret_val = v,
                Ok(_) => {}
                Err(t) => {
                    self.call_depth -= 1;
                    return Err(t);
                }
            }

            // Run defers (LIFO) & `let own` RAII cleanup
            for d in defers.into_iter().rev() {
                let mut dummy_d = Vec::new();
                let mut dummy_o = Vec::new();
                let _ = self.exec_block(&d, &mut env, &mut dummy_d, &mut dummy_o)?;
            }
            for (oname, oline) in owned_ptrs.into_iter().rev() {
                if let Some(Value::Int(ptr)) = env.get(&oname).cloned() {
                    if ptr >= HEAP_BASE_ADDR {
                        let _ = self.heap_free_ptr(ptr, oline);
                    }
                }
            }

            if let Some(next_args) = tail_next {
                args = next_args;
                continue;
            }

            // Runtime `ensures` contract check (`result` bound to return value)
            if !func.ensures.is_empty() {
                env.insert("result".to_string(), ret_val.clone());
                for ens in &func.ensures {
                    let ok = self.eval_expr(ens, &env)?.as_bool();
                    if !ok {
                        self.call_depth -= 1;
                        return Err(VmTrap {
                            exit_code: TRAP_CONTRACT,
                            code: "E_VM_CONTRACT_ENS",
                            line: ens.span().line,
                            message: format!("함수 `{}`의 `ensures` 사후조건 계약이 위반되었습니다.", func.name),
                        });
                    }
                }
            }

            break Ok(ret_val);
        };

        self.call_depth -= 1;
        final_result
    }

    fn exec_block_with_tco(
        &mut self,
        stmts: &[Stmt],
        self_fn: &str,
        env: &mut HashMap<String, Value>,
        defers: &mut Vec<Vec<Stmt>>,
        owned_ptrs: &mut Vec<(String, usize)>,
        tail_next: &mut Option<Vec<Value>>,
    ) -> Result<Flow, VmTrap> {
        for stmt in stmts {
            // Check direct tail recursion: `return self_fn(a, b, ...);`
            if defers.is_empty() && owned_ptrs.is_empty() {
                if let Stmt::Return { value: Some(Expr::Call { callee, args, .. }), .. } = stmt {
                    if callee == self_fn {
                        let mut evaluated = Vec::with_capacity(args.len());
                        for a in args {
                            evaluated.push(self.eval_expr(a, env)?);
                        }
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
        env: &mut HashMap<String, Value>,
        defers: &mut Vec<Vec<Stmt>>,
        owned_ptrs: &mut Vec<(String, usize)>,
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
        env: &mut HashMap<String, Value>,
        defers: &mut Vec<Vec<Stmt>>,
        owned_ptrs: &mut Vec<(String, usize)>,
    ) -> Result<Flow, VmTrap> {
        match stmt {
            Stmt::Let { name, owned, value, span, .. } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                env.insert(name.clone(), val);
                if *owned {
                    owned_ptrs.push((name.clone(), span.line));
                }
                Ok(Flow::None)
            }
            Stmt::Assign { name, value, span } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                env.insert(name.clone(), val);
                Ok(Flow::None)
            }
            Stmt::FieldAssign { obj, field, value, span } => {
                self.tick(span.line)?;
                let val = self.eval_expr(value, env)?;
                if let Some(Value::Struct { fields, .. }) = env.get_mut(obj) {
                    fields.insert(field.clone(), val);
                }
                Ok(Flow::None)
            }
            Stmt::IndexAssign { obj, index, value, span } => {
                self.tick(span.line)?;
                let idx = self.eval_expr(index, env)?.as_i64();
                let val = self.eval_expr(value, env)?;
                if let Some(Value::Array(arr)) = env.get_mut(obj) {
                    if idx >= 0 && (idx as usize) < arr.len() {
                        arr[idx as usize] = val;
                    } else {
                        return Err(VmTrap {
                            exit_code: TRAP_OOB,
                            code: "E_VM_OOB",
                            line: span.line,
                            message: format!("배열 인덱스 범위 초과: index={}, len={}", idx, arr.len()),
                        });
                    }
                }
                Ok(Flow::None)
            }
            Stmt::If { cond, then_body, else_body, span } => {
                self.tick(span.line)?;
                if self.eval_expr(cond, env)?.as_bool() {
                    self.exec_block(then_body, env, defers, owned_ptrs)
                } else {
                    self.exec_block(else_body, env, defers, owned_ptrs)
                }
            }
            Stmt::While { cond, invariant, body, span } => {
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
                    match self.exec_block(body, env, defers, owned_ptrs)? {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::None)
            }
            Stmt::Loop { body, span } => {
                loop {
                    self.tick(span.line)?;
                    match self.exec_block(body, env, defers, owned_ptrs)? {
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
                    let matched = match (&arm.pattern, &subj) {
                        (MatchPattern::Wildcard, _) => true,
                        (MatchPattern::Int(n), Value::Int(v)) => *n == *v,
                        (
                            MatchPattern::EnumVariant { enum_name, variant, bindings },
                            Value::Enum { enum_name: se, variant: sv, fields },
                        ) => {
                            let name_ok = enum_name.as_deref().map_or(true, |e| e == se);
                            if name_ok && variant == sv {
                                for (idx, b) in bindings.iter().enumerate() {
                                    if let Some(fv) = fields.get(idx) {
                                        env.insert(b.clone(), fv.clone());
                                    }
                                }
                                true
                            } else {
                                false
                            }
                        }
                        _ => false,
                    };
                    if matched {
                        return self.exec_block(&arm.body, env, defers, owned_ptrs);
                    }
                }
                Ok(Flow::None)
            }
            Stmt::Defer { body, .. } => {
                defers.push(body.clone());
                Ok(Flow::None)
            }
            Stmt::Region { body, .. } | Stmt::Unsafe { body, .. } => {
                let mut inner_defers = Vec::new();
                let mut inner_owned = Vec::new();
                let flow = self.exec_block(body, env, &mut inner_defers, &mut inner_owned)?;
                for d in inner_defers.into_iter().rev() {
                    let mut dd = Vec::new();
                    let mut do_ = Vec::new();
                    let _ = self.exec_block(&d, env, &mut dd, &mut do_)?;
                }
                for (oname, oline) in inner_owned.into_iter().rev() {
                    if let Some(Value::Int(ptr)) = env.get(&oname).cloned() {
                        if ptr >= HEAP_BASE_ADDR {
                            let _ = self.heap_free_ptr(ptr, oline);
                        }
                    }
                }
                Ok(flow)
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

    fn eval_expr(&mut self, expr: &Expr, env: &HashMap<String, Value>) -> Result<Value, VmTrap> {
        match expr {
            Expr::Int { value, .. } => Ok(Value::Int(*value)),
            Expr::Float { value, .. } => Ok(Value::Float(*value)),
            Expr::Bool { value, .. } => Ok(Value::Bool(*value)),
            Expr::Str { value, .. } => Ok(Value::Str(value.clone())),
            Expr::Ident { name, span } => {
                if let Some(v) = env.get(name) {
                    return Ok(v.clone());
                }
                if let Some(v) = self.consts.get(name) {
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
            Expr::Unary { op, operand, .. } => {
                let v = self.eval_expr(operand, env)?;
                Ok(match op {
                    UnaryOp::Neg => match v {
                        Value::Float(f) => Value::Float(-f),
                        _ => Value::Int(v.as_i64().wrapping_neg()),
                    },
                    UnaryOp::Not => Value::Bool(!v.as_bool()),
                })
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
                if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                    let a = lv.as_f64();
                    let b = rv.as_f64();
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
                // Closure variable invocation
                if let Some(val) = env.get(callee).cloned() {
                    if let Value::Closure { params, body, captures } = val {
                        let mut evaluated = Vec::with_capacity(args.len());
                        for a in args {
                            evaluated.push(self.eval_expr(a, env)?);
                        }
                        return self.call_closure(&params, &body, &captures, evaluated, span.line);
                    }
                }
                let mut evaluated = Vec::with_capacity(args.len());
                for a in args {
                    evaluated.push(self.eval_expr(a, env)?);
                }
                if self.externs.contains(callee) {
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
                    return self.call_function(callee, evaluated, span.line);
                }
                self.call_builtin(callee, evaluated, span.line)
            }
            Expr::CallExpr { callee, args, span } => {
                let cv = self.eval_expr(callee, env)?;
                let mut evaluated = Vec::with_capacity(args.len());
                for a in args {
                    evaluated.push(self.eval_expr(a, env)?);
                }
                match cv {
                    Value::Closure { params, body, captures } => {
                        self.call_closure(&params, &body, &captures, evaluated, span.line)
                    }
                    Value::FnRef(fname) => self.call_function(&fname, evaluated, span.line),
                    _ => Err(VmTrap {
                        exit_code: 1,
                        code: "E_VM_NOT_CALLABLE",
                        line: span.line,
                        message: "호출 가능한 함수 또는 클로저가 아닙니다.".to_string(),
                    }),
                }
            }
            Expr::Field { obj, field, .. } => {
                let ov = self.eval_expr(obj, env)?;
                match ov {
                    Value::Struct { fields, .. } => {
                        Ok(fields.get(field).cloned().unwrap_or(Value::Int(0)))
                    }
                    _ => Ok(Value::Int(0)),
                }
            }
            Expr::Index { obj, index, span } => {
                let ov = self.eval_expr(obj, env)?;
                let idx = self.eval_expr(index, env)?.as_i64();
                match ov {
                    Value::Array(items) => {
                        if idx >= 0 && (idx as usize) < items.len() {
                            Ok(items[idx as usize].clone())
                        } else {
                            Err(VmTrap {
                                exit_code: TRAP_OOB,
                                code: "E_VM_OOB",
                                line: span.line,
                                message: format!("배열 인덱스 범위 초과: index={}, len={}", idx, items.len()),
                            })
                        }
                    }
                    _ => Ok(Value::Int(0)),
                }
            }
            Expr::ArrayLit { items, .. } => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(self.eval_expr(it, env)?);
                }
                Ok(Value::Array(out))
            }
            Expr::StructLit { name, fields, .. } => {
                let mut map = HashMap::new();
                for (k, v) in fields {
                    map.insert(k.clone(), self.eval_expr(v, env)?);
                }
                Ok(Value::Struct { name: name.clone(), fields: map })
            }
            Expr::EnumLit { enum_name, variant, args, .. } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval_expr(a, env)?);
                }
                Ok(Value::Enum {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    fields: vals,
                })
            }
            Expr::IfExpr { cond, then_branch, else_branch, .. } => {
                let branch = if self.eval_expr(cond, env)?.as_bool() {
                    then_branch
                } else {
                    else_branch
                };
                self.eval_block_as_expr(branch, env)
            }
            Expr::Closure { params, body, .. } => Ok(Value::Closure {
                params: params.clone(),
                body: body.clone(),
                captures: env.clone(),
            }),
        }
    }

    fn eval_block_as_expr(&mut self, stmts: &[Stmt], env: &HashMap<String, Value>) -> Result<Value, VmTrap> {
        let mut local_env = env.clone();
        let mut defers = Vec::new();
        let mut owned = Vec::new();
        for (idx, s) in stmts.iter().enumerate() {
            if idx + 1 == stmts.len() {
                if let Stmt::ExprStmt { expr, .. } = s {
                    return self.eval_expr(expr, &local_env);
                }
            }
            if let Flow::Return(v) = self.exec_stmt(s, &mut local_env, &mut defers, &mut owned)? {
                return Ok(v);
            }
        }
        Ok(Value::Int(0))
    }

    fn call_closure(
        &mut self,
        params: &[String],
        body: &[Stmt],
        captures: &HashMap<String, Value>,
        args: Vec<Value>,
        line: usize,
    ) -> Result<Value, VmTrap> {
        if self.call_depth >= MAX_CALL_DEPTH {
            return Err(VmTrap {
                exit_code: TRAP_STACK_OVERFLOW,
                code: "E_VM_STACK_OVERFLOW",
                line,
                message: "클로저 호출 스택 깊이 한도를 초과했습니다.".to_string(),
            });
        }
        self.call_depth += 1;
        let mut env = captures.clone();
        for (idx, p) in params.iter().enumerate() {
            env.insert(p.clone(), args.get(idx).cloned().unwrap_or(Value::Int(0)));
        }
        let mut defers = Vec::new();
        let mut owned = Vec::new();
        let res = match self.exec_block(body, &mut env, &mut defers, &mut owned) {
            Ok(Flow::Return(v)) => Ok(v),
            Ok(_) => Ok(Value::Int(0)),
            Err(t) => Err(t),
        };
        self.call_depth -= 1;
        res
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
            // Generational Quarantined Heap
            "mem_alloc" => {
                let sz = a0.max(0) as usize;
                let ptr = self.heap_alloc(sz, line, None)?;
                Ok(Value::Int(ptr))
            }
            "mem_free" => {
                self.heap_free_ptr(a0, line)?;
                Ok(Value::Int(0))
            }
            "mem_set_i64" => {
                let (slot, off) = self.resolve_slot(a0, a1.wrapping_mul(8), 8, line)?;
                self.heap[slot].data[off..off + 8].copy_from_slice(&a2.to_le_bytes());
                Ok(Value::Int(0))
            }
            "mem_get_i64" => {
                let (slot, off) = self.resolve_slot(a0, a1.wrapping_mul(8), 8, line)?;
                let mut buf = [0u8; 8];
                buf.copy_from_slice(&self.heap[slot].data[off..off + 8]);
                Ok(Value::Int(i64::from_le_bytes(buf)))
            }
            "mem_set_u8" => {
                let (slot, off) = self.resolve_slot(a0, a1, 1, line)?;
                self.heap[slot].data[off] = (a2 & 0xFF) as u8;
                Ok(Value::Int(0))
            }
            "mem_get_u8" => {
                let (slot, off) = self.resolve_slot(a0, a1, 1, line)?;
                Ok(Value::Int(self.heap[slot].data[off] as i64))
            }
            "mem_set_f64" => {
                let (slot, off) = self.resolve_slot(a0, a1.wrapping_mul(8), 8, line)?;
                let bits = args.get(2).map(Value::as_f64).unwrap_or(0.0).to_bits();
                self.heap[slot].data[off..off + 8].copy_from_slice(&bits.to_le_bytes());
                Ok(Value::Int(0))
            }
            "mem_get_f64" => {
                let (slot, off) = self.resolve_slot(a0, a1.wrapping_mul(8), 8, line)?;
                let mut buf = [0u8; 8];
                buf.copy_from_slice(&self.heap[slot].data[off..off + 8]);
                Ok(Value::Float(f64::from_bits(u64::from_le_bytes(buf))))
            }
            // OWN-ISLAND Tier 2 + Tier 4
            "island_new" => {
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
                        blocks: Vec::new(),
                    },
                );
                Ok(Value::Int(id))
            }
            "island_alloc" => {
                let sz = a1.max(8) as usize;
                let (frozen, dropped) = match self.islands.get(&a0) {
                    Some(isl) => (isl.frozen, isl.dropped),
                    None => return Ok(Value::Int(0)),
                };
                if frozen || dropped {
                    return Ok(Value::Int(0));
                }
                let ptr = self.heap_alloc(sz, line, Some(a0))?;
                let slot_idx = ((ptr - HEAP_BASE_ADDR) / HEAP_SLOT_STRIDE) as usize;
                if let Some(isl) = self.islands.get_mut(&a0) {
                    isl.bytes_used += sz;
                    isl.blocks.push(slot_idx);
                    self.island_bytes_total += sz;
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
                let mut remaining_rc = 0i64;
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
                            to_free = std::mem::take(&mut isl.blocks);
                        }
                    }
                }
                for slot in to_free {
                    if let Some(blk) = self.heap.get_mut(slot) {
                        if !blk.freed {
                            blk.freed = true;
                            blk.free_line = line;
                            self.live_bytes = self.live_bytes.saturating_sub(blk.data.len());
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
                let cap = a0.clamp(1, 4096) as usize;
                let obj_size = a1.clamp(8, 4096) as usize;
                let id = self.next_cslab_id;
                self.next_cslab_id += 1;
                self.cslabs.insert(
                    id,
                    CslabState {
                        obj_size,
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
                let heap_slot = ((ptr - HEAP_BASE_ADDR) / HEAP_SLOT_STRIDE) as usize;
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    sl.slots[idx] = Some(heap_slot);
                    sl.pins[idx] = 0;
                }
                Ok(Value::Int(idx as i64))
            }
            "cslab_pin" => {
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    let idx = a1 as usize;
                    if idx < sl.pins.len() && sl.slots[idx].is_some() {
                        sl.pins[idx] += 1;
                        return Ok(Value::Int(sl.pins[idx] as i64));
                    }
                }
                Ok(Value::Int(0))
            }
            "cslab_unpin" => {
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    let idx = a1 as usize;
                    if idx < sl.pins.len() && sl.pins[idx] > 0 {
                        sl.pins[idx] -= 1;
                        return Ok(Value::Int(sl.pins[idx] as i64));
                    }
                }
                Ok(Value::Int(0))
            }
            "cslab_get_ptr" => {
                if let Some(sl) = self.cslabs.get(&a0) {
                    let idx = a1 as usize;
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
                            blk.freed = true;
                            blk.free_line = line;
                            self.live_bytes = self.live_bytes.saturating_sub(blk.data.len());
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
                if let Some(sl) = self.cslabs.get_mut(&a0) {
                    sl.freed = true;
                    for s in &mut sl.slots {
                        if let Some(hs) = s.take() {
                            to_free.push(hs);
                        }
                    }
                }
                for hs in to_free {
                    if let Some(blk) = self.heap.get_mut(hs) {
                        if !blk.freed {
                            blk.freed = true;
                            blk.free_line = line;
                            self.live_bytes = self.live_bytes.saturating_sub(blk.data.len());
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
                match target {
                    Value::FnRef(fname) => self.call_function(&fname, call_args, line),
                    Value::Closure { params, body, captures } => {
                        self.call_closure(&params, &body, &captures, call_args, line)
                    }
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
            _ => Err(VmTrap {
                exit_code: 1,
                code: "E_VM_UNKNOWN_BUILTIN",
                line,
                message: format!("지원되지 않는 내장 함수 `{}`입니다.", name),
            }),
        }
    }
}
