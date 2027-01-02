//! `MirModule` -> x86-64 머신코드 생성기 (`Win64` / `SysV64` Calling Convention)

use std::collections::{HashMap, HashSet};

use sn_mir::{MirBinOp, MirExpr, MirFunction, MirModule, MirStmt, MirType, MirUnaryOp};

use crate::config::{
    LINUX_SYS_EXIT, LINUX_SYS_WRITE, RUNTIME_PRINT_I64_SYM, STACK_ALIGNMENT,
    WIN32_CREATE_ALWAYS, WIN32_FILE_ATTR_NORMAL, WIN32_FILE_SHARE_READ, WIN32_GENERIC_READ,
    WIN32_GENERIC_WRITE, WIN32_HEAP_ZERO_MEMORY, WIN32_INFINITE,
    WIN32_MOVEFILE_REPLACE_EXISTING, WIN32_OPEN_EXISTING, WIN32_STARTUPINFOA_SIZE,
    WIN32_STD_OUTPUT_HANDLE, WIN64_SHADOW_SPACE,
};
use crate::opt::optimize_module;
use crate::x64::{Cond, IatReloc, Label, Reg, X64Buf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VarLoc {
    Reg(Reg),
    Stack(i32),
}

fn neg_cond(c: Cond) -> Cond {
    match c {
        Cond::E => Cond::Ne,
        Cond::Ne => Cond::E,
        Cond::L => Cond::Ge,
        Cond::Ge => Cond::L,
        Cond::Le => Cond::G,
        Cond::G => Cond::Le,
    }
}

fn cmp_to_cond(op: MirBinOp) -> Option<Cond> {
    match op {
        MirBinOp::Eq => Some(Cond::E),
        MirBinOp::Ne => Some(Cond::Ne),
        MirBinOp::Lt => Some(Cond::L),
        MirBinOp::Le => Some(Cond::Le),
        MirBinOp::Gt => Some(Cond::G),
        MirBinOp::Ge => Some(Cond::Ge),
        _ => None,
    }
}

fn collect_var_freq_expr(e: &MirExpr, weight: u64, freq: &mut HashMap<String, u64>) {
    match e {
        MirExpr::Var(n) => {
            *freq.entry(n.clone()).or_insert(0) += weight;
        }
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            collect_var_freq_expr(inner, weight, freq);
        }
        MirExpr::Binary(_, l, r) => {
            collect_var_freq_expr(l, weight, freq);
            collect_var_freq_expr(r, weight, freq);
        }
        MirExpr::Call(_, args) => {
            for a in args {
                collect_var_freq_expr(a, weight, freq);
            }
        }
        _ => {}
    }
}

fn collect_var_freq_stmts(stmts: &[MirStmt], weight: u64, freq: &mut HashMap<String, u64>) {
    for st in stmts {
        match st {
            MirStmt::Let { name, value, .. } | MirStmt::Assign { name, value } => {
                *freq.entry(name.clone()).or_insert(0) += weight;
                collect_var_freq_expr(value, weight, freq);
            }
            MirStmt::ExprStmt(e) | MirStmt::Return(Some(e)) => {
                collect_var_freq_expr(e, weight, freq);
            }
            MirStmt::Return(None) => {}
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                collect_var_freq_expr(cond, weight, freq);
                collect_var_freq_stmts(then_body, weight, freq);
                collect_var_freq_stmts(else_body, weight, freq);
            }
            MirStmt::While { cond, body, .. } => {
                let lw = weight.saturating_mul(16);
                collect_var_freq_expr(cond, lw, freq);
                collect_var_freq_stmts(body, lw, freq);
            }
            MirStmt::UnsafeBlock(body) => {
                collect_var_freq_stmts(body, weight, freq);
            }
            MirStmt::Prove(_) | MirStmt::Decreases(_) | MirStmt::Break | MirStmt::Continue => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    WinExe,
    WinDll,
    LinuxElf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallingConv {
    Win64,
    SysV64,
}

impl CallingConv {
    fn arg_regs(self) -> &'static [Reg] {
        match self {
            CallingConv::Win64 => &[Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9],
            CallingConv::SysV64 => &[Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9],
        }
    }

    fn shadow_space(self) -> i32 {
        match self {
            CallingConv::Win64 => WIN64_SHADOW_SPACE,
            CallingConv::SysV64 => 0,
        }
    }

    fn incoming_stack_base(self) -> i32 {
        match self {
            CallingConv::Win64 => 48, // saved rbp(8) + ret(8) + shadow(32)
            CallingConv::SysV64 => 16, // saved rbp(8) + ret(8)
        }
    }
}

/// 컴파일된 x86-64 코드 섹션 결과
pub struct CompiledCode {
    pub bytes: Vec<u8>,
    pub iat_relocs: Vec<IatReloc>,
    pub exports: Vec<(String, u32)>,
}

fn is_scalar_type(ty: &MirType) -> bool {
    matches!(
        ty.unwrap_security(),
        MirType::I32 | MirType::I64 | MirType::U64 | MirType::F64 | MirType::F32 | MirType::Bool | MirType::Void
    )
}

fn is_compilable_fn(f: &MirFunction) -> bool {
    if !is_scalar_type(&f.ret_type) {
        return false;
    }
    f.params.iter().all(|p| is_scalar_type(&p.ty))
}

fn align_up_i32(v: i32, align: i32) -> i32 {
    let rem = v % align;
    if rem == 0 { v } else { v + (align - rem) }
}

fn collect_locals_and_stats(
    stmts: &[MirStmt],
    locals: &mut Vec<String>,
    max_temp: &mut usize,
    max_call_args: &mut usize,
) {
    for st in stmts {
        match st {
            MirStmt::Let { name, value, .. } => {
                if !locals.contains(name) {
                    locals.push(name.clone());
                }
                scan_expr_stats(value, 0, max_temp, max_call_args);
            }
            MirStmt::Assign { value, .. } | MirStmt::ExprStmt(value) => {
                scan_expr_stats(value, 0, max_temp, max_call_args);
            }
            MirStmt::Return(Some(value)) => {
                scan_expr_stats(value, 0, max_temp, max_call_args);
            }
            MirStmt::Return(None) => {}
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                scan_expr_stats(cond, 0, max_temp, max_call_args);
                collect_locals_and_stats(then_body, locals, max_temp, max_call_args);
                collect_locals_and_stats(else_body, locals, max_temp, max_call_args);
            }
            MirStmt::While { cond, body, .. } => {
                scan_expr_stats(cond, 0, max_temp, max_call_args);
                collect_locals_and_stats(body, locals, max_temp, max_call_args);
            }
            MirStmt::UnsafeBlock(body) => {
                collect_locals_and_stats(body, locals, max_temp, max_call_args);
            }
            MirStmt::Prove(_) | MirStmt::Decreases(_) | MirStmt::Break | MirStmt::Continue => {}
        }
    }
}

fn scan_expr_stats(e: &MirExpr, depth: usize, max_temp: &mut usize, max_call_args: &mut usize) {
    match e {
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            scan_expr_stats(inner, depth, max_temp, max_call_args);
        }
        MirExpr::Binary(_, l, r) => {
            scan_expr_stats(l, depth, max_temp, max_call_args);
            let need = depth + 1;
            if need > *max_temp {
                *max_temp = need;
            }
            scan_expr_stats(r, depth + 1, max_temp, max_call_args);
        }
        MirExpr::Call(_, args) => {
            if args.len() > *max_call_args {
                *max_call_args = args.len();
            }
            let need = depth + args.len();
            if need > *max_temp {
                *max_temp = need;
            }
            for (i, a) in args.iter().enumerate() {
                scan_expr_stats(a, depth + i, max_temp, max_call_args);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy)]
struct RuntimeLabels {
    print_i64: Label,
    mem_alloc: Label,
    mem_free: Label,
    fs_read_bytes: Label,
    fs_write_bytes: Label,
    cli_arg_copy: Label,
    sys_write_buf: Label,
    fs_mkdir: Label,
    fs_remove: Label,
    fs_rename: Label,
    proc_run: Label,
    sys_time_ms: Label,
    dll_open: Label,
    dll_sym: Label,
    dll_call0: Label,
    dll_call1: Label,
    dll_call2: Label,
    dll_call3: Label,
    dll_call4: Label,
}

fn stmt_mutates_var(stmts: &[MirStmt], var: &str) -> bool {
    for st in stmts {
        match st {
            MirStmt::Assign { name, .. } | MirStmt::Let { name, .. } if name == var => return true,
            MirStmt::If {
                then_body,
                else_body,
                ..
            } => {
                if stmt_mutates_var(then_body, var) || stmt_mutates_var(else_body, var) {
                    return true;
                }
            }
            MirStmt::While { body, .. } | MirStmt::UnsafeBlock(body)
                if stmt_mutates_var(body, var) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

fn expr_find_div_var(e: &MirExpr, idx_var: &str, non_zero: &HashSet<String>) -> Option<String> {
    match e {
        MirExpr::Binary(MirBinOp::Div, l, r) => {
            if matches!(l.as_ref(), MirExpr::Var(ln) if ln == idx_var) {
                if let MirExpr::Var(rn) = r.as_ref() {
                    if rn != idx_var && non_zero.contains(rn) {
                        return Some(rn.clone());
                    }
                }
            }
            expr_find_div_var(l, idx_var, non_zero)
                .or_else(|| expr_find_div_var(r, idx_var, non_zero))
        }
        MirExpr::Binary(_, l, r) => expr_find_div_var(l, idx_var, non_zero)
            .or_else(|| expr_find_div_var(r, idx_var, non_zero)),
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            expr_find_div_var(inner, idx_var, non_zero)
        }
        MirExpr::Call(_, args) => args
            .iter()
            .find_map(|a| expr_find_div_var(a, idx_var, non_zero)),
        _ => None,
    }
}

fn stmt_find_div_var(stmts: &[MirStmt], idx_var: &str, non_zero: &HashSet<String>) -> Option<String> {
    for st in stmts {
        let found = match st {
            MirStmt::Let { value, .. }
            | MirStmt::Assign { value, .. }
            | MirStmt::ExprStmt(value)
            | MirStmt::Return(Some(value)) => expr_find_div_var(value, idx_var, non_zero),
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => expr_find_div_var(cond, idx_var, non_zero)
                .or_else(|| stmt_find_div_var(then_body, idx_var, non_zero))
                .or_else(|| stmt_find_div_var(else_body, idx_var, non_zero)),
            MirStmt::While { cond, body, .. } => expr_find_div_var(cond, idx_var, non_zero)
                .or_else(|| stmt_find_div_var(body, idx_var, non_zero)),
            MirStmt::UnsafeBlock(body) => stmt_find_div_var(body, idx_var, non_zero),
            MirStmt::Return(None)
            | MirStmt::Prove(_)
            | MirStmt::Decreases(_)
            | MirStmt::Break
            | MirStmt::Continue => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn has_loop_div_candidate(stmts: &[MirStmt], non_zero: &HashSet<String>) -> bool {
    for st in stmts {
        if let MirStmt::While {
            cond: MirExpr::Binary(MirBinOp::Lt | MirBinOp::Le, l, r),
            body,
            ..
        } = st
        {
            if let (MirExpr::Var(idx), MirExpr::Var(_)) = (l.as_ref(), r.as_ref()) {
                if let Some(d) = stmt_find_div_var(body, idx, non_zero) {
                    if !stmt_mutates_var(body, &d) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn is_inline_builtin(callee: &str, arg_len: usize) -> bool {
    matches!(
        (callee, arg_len),
        ("abs", 1)
            | ("min", 2)
            | ("max", 2)
            | ("clamp", 3)
            | ("sanitize_i32", 3)
            | ("bit_and", 2)
            | ("bit_or", 2)
            | ("bit_xor", 2)
            | ("shl", 2)
            | ("shr", 2)
            | ("mem_get_u8", 2)
            | ("mem_get_i64", 2)
            | ("mem_set_u8", 3)
            | ("mem_set_i64", 3)
    )
}

fn expr_has_any_call(e: &MirExpr) -> bool {
    match e {
        MirExpr::Call(callee, args) => {
            if is_inline_builtin(callee, args.len()) {
                args.iter().any(expr_has_any_call)
            } else {
                true
            }
        }
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            expr_has_any_call(inner)
        }
        MirExpr::Binary(_, l, r) => expr_has_any_call(l) || expr_has_any_call(r),
        _ => false,
    }
}

fn stmts_have_any_call(stmts: &[MirStmt]) -> bool {
    stmts.iter().any(|st| match st {
        MirStmt::Let { value, .. }
        | MirStmt::Assign { value, .. }
        | MirStmt::ExprStmt(value)
        | MirStmt::Return(Some(value)) => expr_has_any_call(value),
        MirStmt::Return(None) => false,
        MirStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            expr_has_any_call(cond)
                || stmts_have_any_call(then_body)
                || stmts_have_any_call(else_body)
        }
        MirStmt::While { cond, body, .. } => {
            expr_has_any_call(cond) || stmts_have_any_call(body)
        }
        MirStmt::UnsafeBlock(body) => stmts_have_any_call(body),
        MirStmt::Prove(_) | MirStmt::Decreases(_) | MirStmt::Break | MirStmt::Continue => false,
    })
}

fn is_i32_imm(e: &MirExpr) -> bool {
    matches!(e, MirExpr::Int(k) if *k >= i32::MIN as i64 && *k <= i32::MAX as i64)
}

fn expr_needs_rbp(
    e: &MirExpr,
    var_locs: &HashMap<String, VarLoc>,
    scratch_depth: u8,
    has_spare: bool,
    spare_in_use: bool,
) -> bool {
    match e {
        MirExpr::Int(_) | MirExpr::Float(_) | MirExpr::Bool(_) | MirExpr::Var(_) => false,
        MirExpr::Unary(_, inner) | MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
            expr_needs_rbp(inner, var_locs, scratch_depth, has_spare, spare_in_use)
        }
        MirExpr::Binary(MirBinOp::And | MirBinOp::Or, l, r) => {
            expr_needs_rbp(l, var_locs, scratch_depth, has_spare, spare_in_use)
                || expr_needs_rbp(r, var_locs, scratch_depth, has_spare, spare_in_use)
        }
        MirExpr::Binary(MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv, _, _) => true,
        MirExpr::Binary(op, l, r) => {
            // 우측이 i32 즉치값인 패스트 패스
            if is_i32_imm(r) {
                let fast_ok = !matches!(op, MirBinOp::Div | MirBinOp::Rem)
                    || !matches!(r.as_ref(), MirExpr::Int(0));
                if fast_ok {
                    return expr_needs_rbp(l, var_locs, scratch_depth, has_spare, spare_in_use);
                }
            }
            // 우측이 레지스터 변수인 패스트 패스
            if let MirExpr::Var(rn) = r.as_ref() {
                if matches!(var_locs.get(rn), Some(VarLoc::Reg(_))) {
                    return expr_needs_rbp(l, var_locs, scratch_depth, has_spare, spare_in_use);
                }
            }
            // R10/R11 휘발성 스크래치 레지스터 사용 가능
            if !expr_has_any_call(r) && scratch_depth < 2 {
                return expr_needs_rbp(l, var_locs, scratch_depth + 1, has_spare, spare_in_use)
                    || expr_needs_rbp(r, var_locs, scratch_depth + 1, has_spare, spare_in_use);
            }
            // 스페어 callee-saved 레지스터 사용 가능
            if has_spare && !spare_in_use {
                return expr_needs_rbp(l, var_locs, scratch_depth, has_spare, true)
                    || expr_needs_rbp(r, var_locs, scratch_depth, has_spare, true);
            }
            true
        }
        MirExpr::Call(callee, args) => match (callee.as_str(), args.len()) {
            ("abs", 1) | ("print_i64", 1) | ("print_i32", 1) | ("mem_alloc", 1) | ("mem_free", 1)
            | ("f64_from_i64", 1) | ("f64_to_i64", 1) | ("f64_sqrt", 1) => {
                expr_needs_rbp(&args[0], var_locs, scratch_depth, has_spare, spare_in_use)
            }
            ("shl" | "shr", 2) if matches!(args[1], MirExpr::Int(k) if (0..64).contains(&k)) => {
                expr_needs_rbp(&args[0], var_locs, scratch_depth, has_spare, spare_in_use)
            }
            ("bit_and" | "bit_or", 2) if is_i32_imm(&args[1]) => {
                expr_needs_rbp(&args[0], var_locs, scratch_depth, has_spare, spare_in_use)
            }
            ("bit_and" | "bit_or" | "bit_xor", 2)
                if matches!(&args[0], MirExpr::Var(ln) if matches!(var_locs.get(ln), Some(VarLoc::Reg(_)))) =>
            {
                expr_needs_rbp(&args[1], var_locs, scratch_depth, has_spare, spare_in_use)
            }
            ("min" | "max" | "clamp" | "sanitize_i32" | "bit_and" | "bit_or" | "bit_xor" | "shl"
            | "shr" | "mem_get_u8" | "mem_get_i64" | "mem_set_u8" | "mem_set_i64"
            | "fs_read_bytes" | "fs_write_bytes" | "cli_arg_copy" | "sys_write_buf"
            | "f64_add" | "f64_sub" | "f64_mul" | "f64_div" | "f64_lt" | "f64_eq", _) => true,
            (_, 1) => expr_needs_rbp(&args[0], var_locs, scratch_depth, has_spare, spare_in_use),
            _ => true,
        },
        _ => true,
    }
}

fn cond_needs_rbp(
    cond: &MirExpr,
    var_locs: &HashMap<String, VarLoc>,
    scratch_depth: u8,
    has_spare: bool,
    spare_in_use: bool,
) -> bool {
    match cond {
        MirExpr::Bool(_) => false,
        MirExpr::Unary(MirUnaryOp::Not, inner) => {
            cond_needs_rbp(inner, var_locs, scratch_depth, has_spare, spare_in_use)
        }
        MirExpr::Binary(MirBinOp::And | MirBinOp::Or, l, r) => {
            cond_needs_rbp(l, var_locs, scratch_depth, has_spare, spare_in_use)
                || cond_needs_rbp(r, var_locs, scratch_depth, has_spare, spare_in_use)
        }
        MirExpr::Binary(op, l, r) if cmp_to_cond(*op).is_some() => {
            if let (MirExpr::Var(ln), MirExpr::Var(rn)) = (l.as_ref(), r.as_ref()) {
                if matches!(var_locs.get(ln), Some(VarLoc::Reg(_)))
                    && matches!(var_locs.get(rn), Some(VarLoc::Reg(_)))
                {
                    return false;
                }
            }
            if let (MirExpr::Var(ln), r_expr) = (l.as_ref(), r.as_ref()) {
                if is_i32_imm(r_expr) && matches!(var_locs.get(ln), Some(VarLoc::Reg(_))) {
                    return false;
                }
            }
            if is_i32_imm(r) {
                return expr_needs_rbp(l, var_locs, scratch_depth, has_spare, spare_in_use);
            }
            if let MirExpr::Var(rn) = r.as_ref() {
                if matches!(var_locs.get(rn), Some(VarLoc::Reg(_))) {
                    return expr_needs_rbp(l, var_locs, scratch_depth, has_spare, spare_in_use);
                }
            }
            true
        }
        other => expr_needs_rbp(other, var_locs, scratch_depth, has_spare, spare_in_use),
    }
}

fn stmts_need_rbp(
    stmts: &[MirStmt],
    fn_name: &str,
    param_len: usize,
    var_locs: &HashMap<String, VarLoc>,
    has_spare: bool,
) -> bool {
    stmts.iter().any(|st| match st {
        MirStmt::Let { value, .. } | MirStmt::ExprStmt(value) => {
            expr_needs_rbp(value, var_locs, 0, has_spare, false)
        }
        MirStmt::Assign { name, value } => {
            // `emit_assign_fast`의 `x = x +/- expr` 직접 누적 경로 반영
            if matches!(var_locs.get(name), Some(VarLoc::Reg(_))) {
                if let MirExpr::Binary(MirBinOp::Add | MirBinOp::Sub, l, r) = value {
                    if matches!(l.as_ref(), MirExpr::Var(ln) if ln == name) {
                        return expr_needs_rbp(r, var_locs, 0, has_spare, false);
                    }
                }
            }
            expr_needs_rbp(value, var_locs, 0, has_spare, false)
        }
        MirStmt::Return(Some(MirExpr::Call(callee, args)))
            if callee == fn_name && args.len() == param_len =>
        {
            true
        }
        MirStmt::Return(Some(value)) => expr_needs_rbp(value, var_locs, 0, has_spare, false),
        MirStmt::Return(None) => false,
        MirStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            cond_needs_rbp(cond, var_locs, 0, has_spare, false)
                || stmts_need_rbp(then_body, fn_name, param_len, var_locs, has_spare)
                || stmts_need_rbp(else_body, fn_name, param_len, var_locs, has_spare)
        }
        MirStmt::While { cond, body, .. } => {
            cond_needs_rbp(cond, var_locs, 0, has_spare, false)
                || stmts_need_rbp(body, fn_name, param_len, var_locs, has_spare)
        }
        MirStmt::UnsafeBlock(body) => {
            stmts_need_rbp(body, fn_name, param_len, var_locs, has_spare)
        }
        MirStmt::Prove(_) | MirStmt::Decreases(_) | MirStmt::Break | MirStmt::Continue => false,
    })
}

struct FnGen<'a> {
    buf: &'a mut X64Buf,
    cc: CallingConv,
    fn_name: &'a str,
    param_names: &'a [String],
    body_start: Label,
    fn_labels: &'a HashMap<String, Label>,
    rt: RuntimeLabels,
    var_locs: &'a HashMap<String, VarLoc>,
    non_zero_vars: &'a HashSet<String>,
    call_tmp_reg: Option<Reg>,
    call_tmp_in_use: bool,
    scratch_depth: u8,
    magic_reg_pool: Option<Reg>,
    magic_div: Option<(String, String, Reg)>,
    temp_base_idx: usize,
    temp_depth: usize,
    epilogue: Label,
    loop_labels: Vec<(Label, Label)>,
}

impl<'a> FnGen<'a> {
    fn temp_disp(&self, depth_idx: usize) -> i32 {
        -8 * ((self.temp_base_idx + depth_idx + 1) as i32)
    }

    fn push_temp(&mut self, reg: Reg) -> i32 {
        let disp = self.temp_disp(self.temp_depth);
        self.temp_depth += 1;
        self.buf.mov_mr_rbp(disp, reg);
        disp
    }

    fn pop_temp(&mut self, reg: Reg) {
        self.temp_depth = self.temp_depth.saturating_sub(1);
        let disp = self.temp_disp(self.temp_depth);
        self.buf.mov_rm_rbp(reg, disp);
    }

    fn load_imm(&mut self, dst: Reg, v: i64) {
        if v == 0 {
            self.buf.xor_rr(dst, dst);
        } else if v >= i32::MIN as i64 && v <= i32::MAX as i64 {
            self.buf.mov_ri32_sext(dst, v as i32);
        } else {
            self.buf.mov_ri64(dst, v);
        }
    }

    fn store_var(&mut self, loc: VarLoc, src: Reg) {
        match loc {
            VarLoc::Reg(r) => {
                if r != src {
                    self.buf.mov_rr(r, src);
                }
            }
            VarLoc::Stack(disp) => self.buf.mov_mr_rbp(disp, src),
        }
    }

    fn load_var(&mut self, dst: Reg, loc: VarLoc) {
        match loc {
            VarLoc::Reg(r) => {
                if r != dst {
                    self.buf.mov_rr(dst, r);
                }
            }
            VarLoc::Stack(disp) => self.buf.mov_rm_rbp(dst, disp),
        }
    }

    fn emit_store_expr(&mut self, loc: VarLoc, value: &MirExpr) -> Result<(), String> {
        match (loc, value) {
            (VarLoc::Reg(rd), MirExpr::Int(v)) => {
                self.load_imm(rd, *v);
                return Ok(());
            }
            (VarLoc::Reg(rd), MirExpr::Bool(b)) => {
                self.load_imm(rd, if *b { 1 } else { 0 });
                return Ok(());
            }
            (VarLoc::Reg(rd), MirExpr::Var(src_name)) => {
                if let Some(&sloc) = self.var_locs.get(src_name) {
                    self.load_var(rd, sloc);
                    return Ok(());
                }
            }
            _ => {}
        }
        self.emit_expr(value)?;
        self.store_var(loc, Reg::Rax);
        Ok(())
    }

    fn emit_assign_fast(&mut self, dst_name: &str, dst: VarLoc, value: &MirExpr) -> Result<bool, String> {
        let VarLoc::Reg(rd) = dst else {
            return Ok(false);
        };
        if let MirExpr::Binary(op, l, r) = value {
            if matches!(l.as_ref(), MirExpr::Var(ln) if ln == dst_name) {
                match (op, r.as_ref()) {
                    (MirBinOp::Add, MirExpr::Int(k)) if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 => {
                        self.buf.add_ri32(rd, *k as i32);
                        return Ok(true);
                    }
                    (MirBinOp::Sub, MirExpr::Int(k)) if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 => {
                        self.buf.sub_ri32(rd, *k as i32);
                        return Ok(true);
                    }
                    (MirBinOp::Mul, MirExpr::Int(k)) if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 => {
                        self.buf.imul_rri32(rd, rd, *k as i32);
                        return Ok(true);
                    }
                    (MirBinOp::Add, MirExpr::Var(rn)) => {
                        if let Some(&VarLoc::Reg(rr)) = self.var_locs.get(rn) {
                            self.buf.add_rr(rd, rr);
                            return Ok(true);
                        }
                    }
                    (MirBinOp::Sub, MirExpr::Var(rn)) => {
                        if let Some(&VarLoc::Reg(rr)) = self.var_locs.get(rn) {
                            self.buf.sub_rr(rd, rr);
                            return Ok(true);
                        }
                    }
                    (MirBinOp::Mul, MirExpr::Var(rn)) => {
                        if let Some(&VarLoc::Reg(rr)) = self.var_locs.get(rn) {
                            self.buf.imul_rr(rd, rr);
                            return Ok(true);
                        }
                    }
                    _ => {}
                }
            }
            // x = y + x (교환 법칙 지원)
            if *op == MirBinOp::Add && matches!(r.as_ref(), MirExpr::Var(rn) if rn == dst_name) {
                if let MirExpr::Var(ln) = l.as_ref() {
                    if let Some(&VarLoc::Reg(lr)) = self.var_locs.get(ln) {
                        self.buf.add_rr(rd, lr);
                        return Ok(true);
                    }
                }
            }
            // x = x + expr / x = x - expr (일반 무스필 누적)
            if matches!(op, MirBinOp::Add | MirBinOp::Sub)
                && matches!(l.as_ref(), MirExpr::Var(ln) if ln == dst_name)
            {
                self.emit_expr(r)?;
                if *op == MirBinOp::Add {
                    self.buf.add_rr(rd, Reg::Rax);
                } else {
                    self.buf.sub_rr(rd, Reg::Rax);
                }
                return Ok(true);
            }
        }
        // x = bit_and(x, imm) / bit_or / shl / shr
        if let MirExpr::Call(callee, args) = value {
            if args.len() == 2 && matches!(&args[0], MirExpr::Var(ln) if ln == dst_name) {
                if let MirExpr::Int(k) = args[1] {
                    match callee.as_str() {
                        "shl" if (0..64).contains(&k) => {
                            self.buf.shl_ri8(rd, k as u8);
                            return Ok(true);
                        }
                        "shr" if (0..64).contains(&k) => {
                            self.buf.shr_ri8(rd, k as u8);
                            return Ok(true);
                        }
                        "bit_and" if k >= i32::MIN as i64 && k <= i32::MAX as i64 => {
                            self.buf.and_ri32(rd, k as i32);
                            return Ok(true);
                        }
                        "bit_or" if k >= i32::MIN as i64 && k <= i32::MAX as i64 => {
                            self.buf.or_ri32(rd, k as i32);
                            return Ok(true);
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(false)
    }

    fn emit_cond_jump(&mut self, cond: &MirExpr, jump_on_true: bool, target: Label) -> Result<(), String> {
        match cond {
            MirExpr::Bool(b) => {
                if *b == jump_on_true {
                    self.buf.jmp_label(target);
                }
                return Ok(());
            }
            MirExpr::Unary(MirUnaryOp::Not, inner) => {
                return self.emit_cond_jump(inner, !jump_on_true, target);
            }
            MirExpr::Binary(MirBinOp::And, l, r) => {
                if jump_on_true {
                    let skip = self.buf.new_label();
                    self.emit_cond_jump(l, false, skip)?;
                    self.emit_cond_jump(r, true, target)?;
                    self.buf.bind_label(skip);
                } else {
                    self.emit_cond_jump(l, false, target)?;
                    self.emit_cond_jump(r, false, target)?;
                }
                return Ok(());
            }
            MirExpr::Binary(MirBinOp::Or, l, r) => {
                if jump_on_true {
                    self.emit_cond_jump(l, true, target)?;
                    self.emit_cond_jump(r, true, target)?;
                } else {
                    let skip = self.buf.new_label();
                    self.emit_cond_jump(l, true, skip)?;
                    self.emit_cond_jump(r, false, target)?;
                    self.buf.bind_label(skip);
                }
                return Ok(());
            }
            MirExpr::Binary(op, l, r)
                if matches!(op, MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv) =>
            {
                self.emit_expr(l)?;
                let _d = self.push_temp(Reg::Rax);
                self.emit_expr(r)?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                self.buf.emit_raw(&[
                    0x66, 0x48, 0x0F, 0x6E, 0xC0, // movq xmm0, rax
                    0x66, 0x48, 0x0F, 0x6E, 0xC9, // movq xmm1, rcx
                ]);
                match op {
                    MirBinOp::FAdd => self.buf.emit_raw(&[0xF2, 0x0F, 0x58, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    MirBinOp::FSub => self.buf.emit_raw(&[0xF2, 0x0F, 0x5C, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    MirBinOp::FMul => self.buf.emit_raw(&[0xF2, 0x0F, 0x59, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    MirBinOp::FDiv => self.buf.emit_raw(&[0xF2, 0x0F, 0x5E, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    _ => unreachable!(),
                }
            }
            MirExpr::Binary(op, l, r) => {
                if let Some(base_cc) = cmp_to_cond(*op) {
                    let cc = if jump_on_true { base_cc } else { neg_cond(base_cc) };
                    // 1) Reg vs Reg 직접 비교 (메모리 접근 0회)
                    if let (MirExpr::Var(ln), MirExpr::Var(rn)) = (l.as_ref(), r.as_ref()) {
                        if let (Some(&VarLoc::Reg(lr)), Some(&VarLoc::Reg(rr))) =
                            (self.var_locs.get(ln), self.var_locs.get(rn))
                        {
                            self.buf.cmp_rr(lr, rr);
                            self.buf.jcc_label(cc, target);
                            return Ok(());
                        }
                    }
                    // 2) Reg vs imm32 직접 비교 (메모리 접근 0회)
                    if let (MirExpr::Var(ln), MirExpr::Int(k)) = (l.as_ref(), r.as_ref()) {
                        if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 {
                            if let Some(&VarLoc::Reg(lr)) = self.var_locs.get(ln) {
                                self.buf.cmp_ri32(lr, *k as i32);
                                self.buf.jcc_label(cc, target);
                                return Ok(());
                            }
                        }
                    }
                    // 3) expr vs imm32
                    if let MirExpr::Int(k) = r.as_ref() {
                        if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 {
                            self.emit_expr(l)?;
                            self.buf.cmp_ri32(Reg::Rax, *k as i32);
                            self.buf.jcc_label(cc, target);
                            return Ok(());
                        }
                    }
                    // 4) expr vs Reg
                    if let MirExpr::Var(rn) = r.as_ref() {
                        if let Some(&VarLoc::Reg(rr)) = self.var_locs.get(rn) {
                            self.emit_expr(l)?;
                            self.buf.cmp_rr(Reg::Rax, rr);
                            self.buf.jcc_label(cc, target);
                            return Ok(());
                        }
                    }
                    // 일반 비교
                    self.emit_expr(l)?;
                    self.push_temp(Reg::Rax);
                    self.emit_expr(r)?;
                    self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                    self.pop_temp(Reg::Rax);
                    self.buf.cmp_rr(Reg::Rax, Reg::Rcx);
                    self.buf.jcc_label(cc, target);
                    return Ok(());
                }
            }
            _ => {}
        }
        self.emit_expr(cond)?;
        self.buf.test_rr(Reg::Rax, Reg::Rax);
        self.buf.jcc_label(if jump_on_true { Cond::Ne } else { Cond::E }, target);
        Ok(())
    }

    fn emit_stmt(&mut self, st: &MirStmt) -> Result<(), String> {
        match st {
            MirStmt::Let { name, value, .. } => {
                if let Some(&loc) = self.var_locs.get(name) {
                    self.emit_store_expr(loc, value)?;
                } else {
                    self.emit_expr(value)?;
                }
            }
            MirStmt::Assign { name, value } => {
                let loc = *self
                    .var_locs
                    .get(name)
                    .ok_or_else(|| format!("선언되지 않은 변수 '{name}'에 대입할 수 없습니다."))?;
                if !self.emit_assign_fast(name, loc, value)? {
                    self.emit_store_expr(loc, value)?;
                }
            }
            MirStmt::ExprStmt(e) => {
                self.emit_expr(e)?;
            }
            MirStmt::Return(Some(MirExpr::Call(callee, args)))
                if callee == self.fn_name && args.len() == self.param_names.len() =>
            {
                // 꼬리 재귀 최적화(TCO): 인자 전부 임시 계산 후 파라미터에 일괄 덮어쓰고 본문 처음으로 점프
                let mut disps = Vec::with_capacity(args.len());
                for a in args {
                    self.emit_expr(a)?;
                    disps.push(self.push_temp(Reg::Rax));
                }
                for (i, &disp) in disps.iter().enumerate() {
                    let pname = &self.param_names[i];
                    let loc = self.var_locs[pname];
                    match loc {
                        VarLoc::Reg(r) => self.buf.mov_rm_rbp(r, disp),
                        VarLoc::Stack(dst_disp) => {
                            self.buf.mov_rm_rbp(Reg::Rax, disp);
                            self.buf.mov_mr_rbp(dst_disp, Reg::Rax);
                        }
                    }
                }
                self.temp_depth = self.temp_depth.saturating_sub(disps.len());
                self.buf.jmp_label(self.body_start);
            }
            MirStmt::Return(Some(e)) => {
                self.emit_expr(e)?;
                self.buf.jmp_label(self.epilogue);
            }
            MirStmt::Return(None) => {
                self.buf.xor_rr(Reg::Rax, Reg::Rax);
                self.buf.jmp_label(self.epilogue);
            }
            MirStmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let else_lbl = self.buf.new_label();
                let end_lbl = self.buf.new_label();
                self.emit_cond_jump(cond, false, else_lbl)?;
                for s in then_body {
                    self.emit_stmt(s)?;
                }
                if !else_body.is_empty() {
                    self.buf.jmp_label(end_lbl);
                }
                self.buf.bind_label(else_lbl);
                for s in else_body {
                    self.emit_stmt(s)?;
                }
                if !else_body.is_empty() {
                    self.buf.bind_label(end_lbl);
                }
            }
            MirStmt::While { cond, body, .. } => {
                // 계약 기반 루프 불변 나눗셈 매직 곱셈 버저닝 (`idiv` -> `mul r_magic`, 10배+ 가속)
                let mut versioned = false;
                if self.magic_div.is_none() {
                    if let (
                        Some(r_magic),
                        MirExpr::Binary(cmp_op @ (MirBinOp::Lt | MirBinOp::Le), l, r),
                    ) = (self.magic_reg_pool, cond)
                    {
                        if let (MirExpr::Var(idx_name), MirExpr::Var(bound_name)) =
                            (l.as_ref(), r.as_ref())
                        {
                            if let Some(div_name) =
                                stmt_find_div_var(body, idx_name, self.non_zero_vars)
                            {
                                if !stmt_mutates_var(body, &div_name) {
                                    if let (
                                        Some(&VarLoc::Reg(r_idx)),
                                        Some(&VarLoc::Reg(r_bound)),
                                        Some(&VarLoc::Reg(r_d)),
                                    ) = (
                                        self.var_locs.get(idx_name),
                                        self.var_locs.get(bound_name),
                                        self.var_locs.get(&div_name),
                                    ) {
                                        versioned = true;
                                        let slow_lbl = self.buf.new_label();
                                        let slow_loop = self.buf.new_label();
                                        let fast_lbl = self.buf.new_label();
                                        let exit_lbl = self.buf.new_label();
                                        let cont_cc = cmp_to_cond(*cmp_op).unwrap();
                                        let exit_cc = neg_cond(cont_cc);

                                        // 안전 조건: idx >= 0 && 2 <= d <= 0x7FFF_FFFF && bound <= 0x7FFF_FFFF
                                        self.buf.cmp_ri32(r_idx, 0);
                                        self.buf.jcc_label(Cond::L, slow_lbl);
                                        self.buf.cmp_ri32(r_d, 2);
                                        self.buf.jcc_label(Cond::L, slow_lbl);
                                        self.buf.cmp_ri32(r_d, i32::MAX);
                                        self.buf.jcc_label(Cond::G, slow_lbl);
                                        self.buf.cmp_ri32(r_bound, i32::MAX);
                                        self.buf.jcc_label(Cond::G, slow_lbl);

                                        // magic = (u64::MAX / d) + 1 (루프 진입 전 1회만 계산)
                                        self.buf.mov_ri32_sext(Reg::Rax, -1);
                                        self.buf.xor_rr(Reg::Rdx, Reg::Rdx);
                                        self.buf.div_r(r_d);
                                        self.buf.add_ri32(Reg::Rax, 1);
                                        self.buf.mov_rr(r_magic, Reg::Rax);

                                        // 하단 검사 루프 역전 (반복당 분기 1회)
                                        self.magic_div =
                                            Some((idx_name.clone(), div_name.clone(), r_magic));
                                        self.buf.cmp_rr(r_idx, r_bound);
                                        self.buf.jcc_label(exit_cc, exit_lbl);
                                        self.buf.bind_label(fast_lbl);
                                        for s in body {
                                            self.emit_stmt(s)?;
                                        }
                                        self.buf.cmp_rr(r_idx, r_bound);
                                        self.buf.jcc_label(cont_cc, fast_lbl);
                                        self.buf.jmp_label(exit_lbl);
                                        self.magic_div = None;

                                        // 폴백 경로 (d==1 또는 초대형 범위): 기존 idiv 보장
                                        self.buf.bind_label(slow_lbl);
                                        self.emit_cond_jump(cond, false, exit_lbl)?;
                                        self.buf.bind_label(slow_loop);
                                        for s in body {
                                            self.emit_stmt(s)?;
                                        }
                                        self.emit_cond_jump(cond, true, slow_loop)?;
                                        self.buf.bind_label(exit_lbl);
                                    }
                                }
                            }
                        }
                    }
                }
                if !versioned {
                    let loop_lbl = self.buf.new_label();
                    let cont_lbl = self.buf.new_label();
                    let exit_lbl = self.buf.new_label();
                    self.emit_cond_jump(cond, false, exit_lbl)?;
                    self.buf.bind_label(loop_lbl);
                    self.loop_labels.push((cont_lbl, exit_lbl));
                    for s in body {
                        self.emit_stmt(s)?;
                    }
                    self.loop_labels.pop();
                    self.buf.bind_label(cont_lbl);
                    self.emit_cond_jump(cond, true, loop_lbl)?;
                    self.buf.bind_label(exit_lbl);
                }
            }
            MirStmt::Prove(_) | MirStmt::Decreases(_) => {}
            MirStmt::UnsafeBlock(body) => {
                for s in body {
                    self.emit_stmt(s)?;
                }
            }
            MirStmt::Break => {
                if let Some(&(_, exit_lbl)) = self.loop_labels.last() {
                    self.buf.jmp_label(exit_lbl);
                }
            }
            MirStmt::Continue => {
                if let Some(&(cont_lbl, _)) = self.loop_labels.last() {
                    self.buf.jmp_label(cont_lbl);
                }
            }
        }
        Ok(())
    }

    fn emit_expr(&mut self, expr: &MirExpr) -> Result<(), String> {
        match expr {
            MirExpr::Int(v) => {
                if *v >= i32::MIN as i64 && *v <= i32::MAX as i64 {
                    if *v == 0 {
                        self.buf.xor_rr(Reg::Rax, Reg::Rax);
                    } else {
                        self.buf.mov_ri32_sext(Reg::Rax, *v as i32);
                    }
                } else {
                    self.buf.mov_ri64(Reg::Rax, *v);
                }
            }
            MirExpr::Float(bits) => {
                self.load_imm(Reg::Rax, *bits as i64);
            }
            MirExpr::Bool(b) => {
                if *b {
                    self.buf.mov_ri32_sext(Reg::Rax, 1);
                } else {
                    self.buf.xor_rr(Reg::Rax, Reg::Rax);
                }
            }
            MirExpr::Var(name) => {
                let loc = *self
                    .var_locs
                    .get(name)
                    .ok_or_else(|| format!("네이티브 코드젠 오류: 알 수 없는 변수 '{name}'입니다."))?;
                self.load_var(Reg::Rax, loc);
            }
            MirExpr::OkVal(inner) | MirExpr::Try(inner) => {
                self.emit_expr(inner)?;
            }
            MirExpr::Unary(op, inner) => {
                self.emit_expr(inner)?;
                match op {
                    MirUnaryOp::Neg => self.buf.neg_r(Reg::Rax),
                    MirUnaryOp::Not => {
                        self.buf.test_rr(Reg::Rax, Reg::Rax);
                        self.buf.setcc_al(Cond::E);
                        self.buf.movzx_rax_al();
                    }
                }
            }
            MirExpr::Binary(MirBinOp::And, l, r) => {
                let false_lbl = self.buf.new_label();
                let end_lbl = self.buf.new_label();
                self.emit_expr(l)?;
                self.buf.test_rr(Reg::Rax, Reg::Rax);
                self.buf.jcc_label(Cond::E, false_lbl);
                self.emit_expr(r)?;
                self.buf.test_rr(Reg::Rax, Reg::Rax);
                self.buf.setcc_al(Cond::Ne);
                self.buf.movzx_rax_al();
                self.buf.jmp_label(end_lbl);
                self.buf.bind_label(false_lbl);
                self.buf.xor_rr(Reg::Rax, Reg::Rax);
                self.buf.bind_label(end_lbl);
            }
            MirExpr::Binary(MirBinOp::Or, l, r) => {
                let true_lbl = self.buf.new_label();
                let end_lbl = self.buf.new_label();
                self.emit_expr(l)?;
                self.buf.test_rr(Reg::Rax, Reg::Rax);
                self.buf.jcc_label(Cond::Ne, true_lbl);
                self.emit_expr(r)?;
                self.buf.test_rr(Reg::Rax, Reg::Rax);
                self.buf.setcc_al(Cond::Ne);
                self.buf.movzx_rax_al();
                self.buf.jmp_label(end_lbl);
                self.buf.bind_label(true_lbl);
                self.buf.mov_ri32_sext(Reg::Rax, 1);
                self.buf.bind_label(end_lbl);
            }
            MirExpr::Binary(op, l, r)
                if matches!(op, MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv) =>
            {
                self.emit_expr(l)?;
                let _d = self.push_temp(Reg::Rax);
                self.emit_expr(r)?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                self.buf.emit_raw(&[
                    0x66, 0x48, 0x0F, 0x6E, 0xC0, // movq xmm0, rax
                    0x66, 0x48, 0x0F, 0x6E, 0xC9, // movq xmm1, rcx
                ]);
                match op {
                    MirBinOp::FAdd => self.buf.emit_raw(&[0xF2, 0x0F, 0x58, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    MirBinOp::FSub => self.buf.emit_raw(&[0xF2, 0x0F, 0x5C, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    MirBinOp::FMul => self.buf.emit_raw(&[0xF2, 0x0F, 0x59, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    MirBinOp::FDiv => self.buf.emit_raw(&[0xF2, 0x0F, 0x5E, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    _ => unreachable!(),
                }
            }
            MirExpr::Binary(op, l, r) => {
                // 즉치 피연산자 패스트 패스 (스택 임시 슬롯 미사용)
                if let MirExpr::Int(k) = r.as_ref() {
                    if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 {
                        self.emit_expr(l)?;
                        match op {
                            MirBinOp::Add => { self.buf.add_ri32(Reg::Rax, *k as i32); return Ok(()); }
                            MirBinOp::Sub => { self.buf.sub_ri32(Reg::Rax, *k as i32); return Ok(()); }
                            MirBinOp::Mul => { self.buf.imul_rri32(Reg::Rax, Reg::Rax, *k as i32); return Ok(()); }
                            MirBinOp::Div | MirBinOp::Rem if *k != 0 => {
                                self.load_imm(Reg::Rcx, *k);
                                self.buf.cqo();
                                self.buf.idiv_r(Reg::Rcx);
                                if *op == MirBinOp::Rem {
                                    self.buf.mov_rr(Reg::Rax, Reg::Rdx);
                                }
                                return Ok(());
                            }
                            MirBinOp::Eq | MirBinOp::Ne | MirBinOp::Lt | MirBinOp::Le | MirBinOp::Gt | MirBinOp::Ge => {
                                self.buf.cmp_ri32(Reg::Rax, *k as i32);
                                self.buf.setcc_al(cmp_to_cond(*op).unwrap());
                                self.buf.movzx_rax_al();
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                }
                // 우측이 레지스터 변수인 경우 패스트 패스 (스택 임시 슬롯 미사용)
                if let MirExpr::Var(rn) = r.as_ref() {
                    if let Some(&VarLoc::Reg(rr)) = self.var_locs.get(rn) {
                        // 매직 곱셈 고속 경로: idx / d -> mov rax, r_idx; mul r_magic; mov rax, rdx
                        if *op == MirBinOp::Div {
                            if let (Some((ref m_idx, ref m_div, r_magic)), MirExpr::Var(ln)) =
                                (&self.magic_div, l.as_ref())
                            {
                                if ln == m_idx && rn == m_div {
                                    if let Some(&VarLoc::Reg(r_idx)) = self.var_locs.get(ln) {
                                        self.buf.mov_rr(Reg::Rax, r_idx);
                                        self.buf.mul_r(*r_magic);
                                        self.buf.mov_rr(Reg::Rax, Reg::Rdx);
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        self.emit_expr(l)?;
                        match op {
                            MirBinOp::Add => { self.buf.add_rr(Reg::Rax, rr); return Ok(()); }
                            MirBinOp::Sub => { self.buf.sub_rr(Reg::Rax, rr); return Ok(()); }
                            MirBinOp::Mul => { self.buf.imul_rr(Reg::Rax, rr); return Ok(()); }
                            MirBinOp::Div | MirBinOp::Rem => {
                                // CGO: requires 계약으로 0 아님이 증명된 변수는 런타임 가드 생략
                                if self.non_zero_vars.contains(rn) {
                                    self.buf.cqo();
                                    self.buf.idiv_r(rr);
                                    if *op == MirBinOp::Rem {
                                        self.buf.mov_rr(Reg::Rax, Reg::Rdx);
                                    }
                                    return Ok(());
                                }
                                self.buf.mov_rr(Reg::Rcx, rr);
                            }
                            MirBinOp::Eq | MirBinOp::Ne | MirBinOp::Lt | MirBinOp::Le | MirBinOp::Gt | MirBinOp::Ge => {
                                self.buf.cmp_rr(Reg::Rax, rr);
                                self.buf.setcc_al(cmp_to_cond(*op).unwrap());
                                self.buf.movzx_rax_al();
                                return Ok(());
                            }
                            _ => { self.buf.mov_rr(Reg::Rcx, rr); }
                        }
                        if matches!(op, MirBinOp::Div | MirBinOp::Rem) {
                            let ok_lbl = self.buf.new_label();
                            let end_lbl = self.buf.new_label();
                            self.buf.test_rr(Reg::Rcx, Reg::Rcx);
                            self.buf.jcc_label(Cond::Ne, ok_lbl);
                            self.buf.xor_rr(Reg::Rax, Reg::Rax);
                            self.buf.jmp_label(end_lbl);
                            self.buf.bind_label(ok_lbl);
                            self.buf.cqo();
                            self.buf.idiv_r(Reg::Rcx);
                            if *op == MirBinOp::Rem {
                                self.buf.mov_rr(Reg::Rax, Reg::Rdx);
                            }
                            self.buf.bind_label(end_lbl);
                            return Ok(());
                        }
                    }
                }

                // R10/R11 휘발성 스크래치 레지스터로 비호출 우측 복합식 무스필 보존
                let used_scratch = if !expr_has_any_call(r) && self.scratch_depth < 2 {
                    let sr = if self.scratch_depth == 0 {
                        Reg::R10
                    } else {
                        Reg::R11
                    };
                    self.scratch_depth += 1;
                    self.emit_expr(l)?;
                    self.buf.mov_rr(sr, Reg::Rax);
                    self.emit_expr(r)?;
                    self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                    self.buf.mov_rr(Reg::Rax, sr);
                    self.scratch_depth -= 1;
                    true
                } else {
                    false
                };
                // 스페어 Callee-Saved 레지스터로 좌측 피연산자 보존 (fib 등 재귀/복합식 무스필)
                let used_spare = if used_scratch {
                    true
                } else if let Some(sr) = self.call_tmp_reg {
                    if !self.call_tmp_in_use {
                        self.call_tmp_in_use = true;
                        self.emit_expr(l)?;
                        self.buf.mov_rr(sr, Reg::Rax);
                        self.emit_expr(r)?;
                        self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                        self.buf.mov_rr(Reg::Rax, sr);
                        self.call_tmp_in_use = false;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !used_spare {
                    self.emit_expr(l)?;
                    self.push_temp(Reg::Rax);
                    self.emit_expr(r)?;
                    self.buf.mov_rr(Reg::Rcx, Reg::Rax); // rhs -> rcx
                    self.pop_temp(Reg::Rax); // lhs -> rax
                }

                match op {
                    MirBinOp::Add => self.buf.add_rr(Reg::Rax, Reg::Rcx),
                    MirBinOp::Sub => self.buf.sub_rr(Reg::Rax, Reg::Rcx),
                    MirBinOp::Mul => self.buf.imul_rr(Reg::Rax, Reg::Rcx),
                    MirBinOp::Div | MirBinOp::Rem => {
                        let skip_guard = matches!(r.as_ref(), MirExpr::Var(vn) if self.non_zero_vars.contains(vn))
                            || matches!(r.as_ref(), MirExpr::Int(c) if *c != 0);
                        if skip_guard {
                            self.buf.cqo();
                            self.buf.idiv_r(Reg::Rcx);
                            if *op == MirBinOp::Rem {
                                self.buf.mov_rr(Reg::Rax, Reg::Rdx);
                            }
                        } else {
                            let ok_lbl = self.buf.new_label();
                            let end_lbl = self.buf.new_label();
                            self.buf.test_rr(Reg::Rcx, Reg::Rcx);
                            self.buf.jcc_label(Cond::Ne, ok_lbl);
                            self.buf.xor_rr(Reg::Rax, Reg::Rax);
                            self.buf.jmp_label(end_lbl);
                            self.buf.bind_label(ok_lbl);
                            self.buf.cqo();
                            self.buf.idiv_r(Reg::Rcx);
                            if *op == MirBinOp::Rem {
                                self.buf.mov_rr(Reg::Rax, Reg::Rdx);
                            }
                            self.buf.bind_label(end_lbl);
                        }
                    }
                    MirBinOp::Eq => self.emit_cmp(Cond::E),
                    MirBinOp::Ne => self.emit_cmp(Cond::Ne),
                    MirBinOp::Lt => self.emit_cmp(Cond::L),
                    MirBinOp::Le => self.emit_cmp(Cond::Le),
                    MirBinOp::Gt => self.emit_cmp(Cond::G),
                    MirBinOp::Ge => self.emit_cmp(Cond::Ge),
                    MirBinOp::And | MirBinOp::Or | MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv => {}
                }
            }
            MirExpr::Call(callee, args) => self.emit_call(callee, args)?,
            other => {
                return Err(format!(
                    "네이티브 x86-64 백엔드에서 아직 지원하지 않는 표현식입니다: {other:?}"
                ));
            }
        }
        Ok(())
    }

    fn emit_cmp(&mut self, cond: Cond) {
        self.buf.cmp_rr(Reg::Rax, Reg::Rcx);
        self.buf.setcc_al(cond);
        self.buf.movzx_rax_al();
    }

    fn emit_call(&mut self, callee: &str, args: &[MirExpr]) -> Result<(), String> {
        match callee {
            "abs" if args.len() == 1 => {
                let done = self.buf.new_label();
                self.emit_expr(&args[0])?;
                self.buf.cmp_ri32(Reg::Rax, 0);
                self.buf.jcc_label(Cond::Ge, done);
                self.buf.neg_r(Reg::Rax);
                self.buf.bind_label(done);
                return Ok(());
            }
            "min" if args.len() == 2 => {
                let done = self.buf.new_label();
                self.emit_expr(&args[0])?;
                self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                self.buf.cmp_rr(Reg::Rax, Reg::Rcx);
                self.buf.jcc_label(Cond::Le, done);
                self.buf.mov_rr(Reg::Rax, Reg::Rcx);
                self.buf.bind_label(done);
                return Ok(());
            }
            "max" if args.len() == 2 => {
                let done = self.buf.new_label();
                self.emit_expr(&args[0])?;
                self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                self.buf.cmp_rr(Reg::Rax, Reg::Rcx);
                self.buf.jcc_label(Cond::Ge, done);
                self.buf.mov_rr(Reg::Rax, Reg::Rcx);
                self.buf.bind_label(done);
                return Ok(());
            }
            "clamp" | "sanitize_i32" if args.len() == 3 => {
                let chk_hi = self.buf.new_label();
                let done = self.buf.new_label();
                self.emit_expr(&args[0])?;
                let d_v = self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                let d_lo = self.push_temp(Reg::Rax);
                self.emit_expr(&args[2])?;
                let d_hi = self.push_temp(Reg::Rax);

                self.buf.mov_rm_rbp(Reg::Rax, d_v);
                self.buf.mov_rm_rbp(Reg::Rcx, d_lo);
                self.buf.cmp_rr(Reg::Rax, Reg::Rcx);
                self.buf.jcc_label(Cond::Ge, chk_hi);
                self.buf.mov_rr(Reg::Rax, Reg::Rcx);
                self.buf.jmp_label(done);

                self.buf.bind_label(chk_hi);
                self.buf.mov_rm_rbp(Reg::Rcx, d_hi);
                self.buf.cmp_rr(Reg::Rax, Reg::Rcx);
                self.buf.jcc_label(Cond::Le, done);
                self.buf.mov_rr(Reg::Rax, Reg::Rcx);

                self.buf.bind_label(done);
                let _ = d_hi;
                self.temp_depth = self.temp_depth.saturating_sub(3);
                return Ok(());
            }
            "print_i64" | "print_i32" if args.len() == 1 => {
                self.emit_expr(&args[0])?;
                if callee == "print_i32" {
                    self.buf.movsxd_rr(Reg::Rax, Reg::Rax);
                }
                let reg0 = self.cc.arg_regs()[0];
                if reg0 != Reg::Rax {
                    self.buf.mov_rr(reg0, Reg::Rax);
                }
                self.buf.call_label(self.rt.print_i64);
                return Ok(());
            }
            "bit_and" | "bit_or" | "bit_xor" | "shl" | "shr" if args.len() == 2 => {
                // 상수 우측 피연산자 패스트 패스 (1명령 즉시 방출)
                if let MirExpr::Int(k) = args[1] {
                    match callee {
                        "shl" if (0..64).contains(&k) => {
                            self.emit_expr(&args[0])?;
                            self.buf.shl_ri8(Reg::Rax, k as u8);
                            return Ok(());
                        }
                        "shr" if (0..64).contains(&k) => {
                            self.emit_expr(&args[0])?;
                            self.buf.shr_ri8(Reg::Rax, k as u8);
                            return Ok(());
                        }
                        "bit_and" if k >= i32::MIN as i64 && k <= i32::MAX as i64 => {
                            self.emit_expr(&args[0])?;
                            self.buf.and_ri32(Reg::Rax, k as i32);
                            return Ok(());
                        }
                        "bit_or" if k >= i32::MIN as i64 && k <= i32::MAX as i64 => {
                            self.emit_expr(&args[0])?;
                            self.buf.or_ri32(Reg::Rax, k as i32);
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                // 좌측이 레지스터 변수인 교환 가능한 비트 연산 무스필 패스트 패스
                if matches!(callee, "bit_and" | "bit_or" | "bit_xor") {
                    if let MirExpr::Var(ln) = &args[0] {
                        if let Some(&VarLoc::Reg(lr)) = self.var_locs.get(ln) {
                            self.emit_expr(&args[1])?;
                            match callee {
                                "bit_and" => self.buf.and_rr(Reg::Rax, lr),
                                "bit_or" => self.buf.or_rr(Reg::Rax, lr),
                                _ => self.buf.xor_rr(Reg::Rax, lr),
                            }
                            return Ok(());
                        }
                    }
                }
                self.emit_expr(&args[0])?;
                self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                match callee {
                    "bit_and" => self.buf.and_rr(Reg::Rax, Reg::Rcx),
                    "bit_or" => self.buf.or_rr(Reg::Rax, Reg::Rcx),
                    "bit_xor" => self.buf.xor_rr(Reg::Rax, Reg::Rcx),
                    "shl" => self.buf.shl_rax_cl(),
                    _ => self.buf.shr_rax_cl(),
                }
                return Ok(());
            }
            "mem_get_u8" | "mem_get_i64" if args.len() == 2 => {
                self.emit_expr(&args[0])?;
                self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                if callee == "mem_get_u8" {
                    self.buf.movzx_rax_byte_ptr_rax_rcx();
                } else {
                    self.buf.mov_rax_qword_ptr_rax_rcx8();
                }
                return Ok(());
            }
            "mem_set_u8" | "mem_set_i64" if args.len() == 3 => {
                self.emit_expr(&args[0])?;
                let d_ptr = self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                let d_idx = self.push_temp(Reg::Rax);
                self.emit_expr(&args[2])?;
                self.buf.mov_rr(Reg::Rdx, Reg::Rax);
                self.buf.mov_rm_rbp(Reg::Rcx, d_idx);
                self.buf.mov_rm_rbp(Reg::Rax, d_ptr);
                if callee == "mem_set_u8" {
                    self.buf.mov_byte_ptr_rax_rcx_dl();
                } else {
                    self.buf.mov_qword_ptr_rax_rcx8_rdx();
                }
                self.temp_depth = self.temp_depth.saturating_sub(2);
                self.buf.xor_rr(Reg::Rax, Reg::Rax);
                return Ok(());
            }
            "mem_alloc" if args.len() == 1 => {
                self.emit_expr(&args[0])?;
                let r0 = self.cc.arg_regs()[0];
                if r0 != Reg::Rax {
                    self.buf.mov_rr(r0, Reg::Rax);
                }
                self.buf.call_label(self.rt.mem_alloc);
                return Ok(());
            }
            "mem_free" if args.len() == 1 => {
                self.emit_expr(&args[0])?;
                let r0 = self.cc.arg_regs()[0];
                if r0 != Reg::Rax {
                    self.buf.mov_rr(r0, Reg::Rax);
                }
                self.buf.call_label(self.rt.mem_free);
                return Ok(());
            }
            "f64_from_i64" if args.len() == 1 => {
                self.emit_expr(&args[0])?;
                self.buf.emit_raw(&[0xF2, 0x48, 0x0F, 0x2A, 0xC0, 0x66, 0x48, 0x0F, 0x7E, 0xC0]);
                return Ok(());
            }
            "f64_to_i64" if args.len() == 1 => {
                self.emit_expr(&args[0])?;
                self.buf.emit_raw(&[0x66, 0x48, 0x0F, 0x6E, 0xC0, 0xF2, 0x48, 0x0F, 0x2C, 0xC0]);
                return Ok(());
            }
            "f64_sqrt" if args.len() == 1 => {
                self.emit_expr(&args[0])?;
                self.buf.emit_raw(&[
                    0x66, 0x48, 0x0F, 0x6E, 0xC0,
                    0xF2, 0x0F, 0x51, 0xC0,
                    0x66, 0x48, 0x0F, 0x7E, 0xC0,
                ]);
                return Ok(());
            }
            "f64_add" | "f64_sub" | "f64_mul" | "f64_div" | "f64_lt" | "f64_eq" if args.len() == 2 => {
                self.emit_expr(&args[0])?;
                let _d = self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                self.buf.mov_rr(Reg::Rcx, Reg::Rax);
                self.pop_temp(Reg::Rax);
                self.buf.emit_raw(&[
                    0x66, 0x48, 0x0F, 0x6E, 0xC0, // movq xmm0, rax
                    0x66, 0x48, 0x0F, 0x6E, 0xC9, // movq xmm1, rcx
                ]);
                match callee {
                    "f64_add" => self.buf.emit_raw(&[0xF2, 0x0F, 0x58, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    "f64_sub" => self.buf.emit_raw(&[0xF2, 0x0F, 0x5C, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    "f64_mul" => self.buf.emit_raw(&[0xF2, 0x0F, 0x59, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    "f64_div" => self.buf.emit_raw(&[0xF2, 0x0F, 0x5E, 0xC1, 0x66, 0x48, 0x0F, 0x7E, 0xC0]),
                    "f64_lt" => self.buf.emit_raw(&[0x31, 0xC0, 0x66, 0x0F, 0x2E, 0xC8, 0x0F, 0x97, 0xC0]),
                    _ => self.buf.emit_raw(&[0x31, 0xC0, 0x66, 0x0F, 0x2E, 0xC1, 0x0F, 0x94, 0xC0, 0x0F, 0x9B, 0xC2, 0x20, 0xD0]),
                }
                return Ok(());
            }
            "sys_write_buf" if args.len() == 2 => {
                self.emit_expr(&args[0])?;
                let d0 = self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                let d1 = self.push_temp(Reg::Rax);
                let regs = self.cc.arg_regs();
                self.buf.mov_rm_rbp(regs[0], d0);
                self.buf.mov_rm_rbp(regs[1], d1);
                self.temp_depth = self.temp_depth.saturating_sub(2);
                self.buf.call_label(self.rt.sys_write_buf);
                return Ok(());
            }
            "fs_read_bytes" | "fs_write_bytes" | "cli_arg_copy" if args.len() == 3 => {
                self.emit_expr(&args[0])?;
                let d0 = self.push_temp(Reg::Rax);
                self.emit_expr(&args[1])?;
                let d1 = self.push_temp(Reg::Rax);
                self.emit_expr(&args[2])?;
                let d2 = self.push_temp(Reg::Rax);
                let regs = self.cc.arg_regs();
                self.buf.mov_rm_rbp(regs[0], d0);
                self.buf.mov_rm_rbp(regs[1], d1);
                self.buf.mov_rm_rbp(regs[2], d2);
                self.temp_depth = self.temp_depth.saturating_sub(3);
                let tgt = match callee {
                    "fs_read_bytes" => self.rt.fs_read_bytes,
                    "fs_write_bytes" => self.rt.fs_write_bytes,
                    _ => self.rt.cli_arg_copy,
                };
                self.buf.call_label(tgt);
                return Ok(());
            }
            "sys_time_ms" if args.is_empty() => {
                self.buf.call_label(self.rt.sys_time_ms);
                return Ok(());
            }
            "fs_mkdir" | "fs_remove" | "proc_run" | "dll_open" | "dll_call0"
                if args.len() == 1 =>
            {
                self.emit_expr(&args[0])?;
                let r0 = self.cc.arg_regs()[0];
                if r0 != Reg::Rax {
                    self.buf.mov_rr(r0, Reg::Rax);
                }
                let tgt = match callee {
                    "fs_mkdir" => self.rt.fs_mkdir,
                    "fs_remove" => self.rt.fs_remove,
                    "proc_run" => self.rt.proc_run,
                    "dll_open" => self.rt.dll_open,
                    _ => self.rt.dll_call0,
                };
                self.buf.call_label(tgt);
                return Ok(());
            }
            "fs_rename" | "dll_sym" | "dll_call1" | "dll_call2" | "dll_call3" | "dll_call4"
                if (callee == "fs_rename" && args.len() == 2)
                    || (callee == "dll_sym" && args.len() == 2)
                    || (callee == "dll_call1" && args.len() == 2)
                    || (callee == "dll_call2" && args.len() == 3)
                    || (callee == "dll_call3" && args.len() == 4)
                    || (callee == "dll_call4" && args.len() == 5) =>
            {
                let mut arg_disps = Vec::with_capacity(args.len());
                for a in args {
                    self.emit_expr(a)?;
                    arg_disps.push(self.push_temp(Reg::Rax));
                }
                let regs = self.cc.arg_regs();
                let shadow = self.cc.shadow_space();
                for (i, &disp) in arg_disps.iter().enumerate() {
                    if i < regs.len() {
                        self.buf.mov_rm_rbp(regs[i], disp);
                    } else {
                        let stack_off = shadow + ((i - regs.len()) as i32) * 8;
                        self.buf.mov_rm_rbp(Reg::Rax, disp);
                        self.buf.mov_mr_rsp(stack_off, Reg::Rax);
                    }
                }
                self.temp_depth = self.temp_depth.saturating_sub(arg_disps.len());
                let tgt = match callee {
                    "fs_rename" => self.rt.fs_rename,
                    "dll_sym" => self.rt.dll_sym,
                    "dll_call1" => self.rt.dll_call1,
                    "dll_call2" => self.rt.dll_call2,
                    "dll_call3" => self.rt.dll_call3,
                    _ => self.rt.dll_call4,
                };
                self.buf.call_label(tgt);
                return Ok(());
            }
            _ => {}
        }

        let target = *self
            .fn_labels
            .get(callee)
            .ok_or_else(|| format!("네이티브 코드젠 오류: 호출 대상 함수 '{callee}'를 찾을 수 없습니다."))?;

        // 1인자 직접 레지스터 호출 패스트 패스 (임시 스택 슬롯 미사용)
        if args.len() == 1 {
            self.emit_expr(&args[0])?;
            let r0 = self.cc.arg_regs()[0];
            if r0 != Reg::Rax {
                self.buf.mov_rr(r0, Reg::Rax);
            }
            self.buf.call_label(target);
            return Ok(());
        }

        // 모든 인자를 임시 슬롯에 먼저 계산해 중첩 호출 시 레지스터 충돌을 원천 차단한다.
        let mut arg_disps = Vec::with_capacity(args.len());
        for a in args {
            self.emit_expr(a)?;
            arg_disps.push(self.push_temp(Reg::Rax));
        }

        let regs = self.cc.arg_regs();
        let shadow = self.cc.shadow_space();
        for (i, &disp) in arg_disps.iter().enumerate() {
            if i < regs.len() {
                self.buf.mov_rm_rbp(regs[i], disp);
            } else {
                let stack_off = shadow + ((i - regs.len()) as i32) * 8;
                self.buf.mov_rm_rbp(Reg::Rax, disp);
                self.buf.mov_mr_rsp(stack_off, Reg::Rax);
            }
        }
        self.temp_depth = self.temp_depth.saturating_sub(arg_disps.len());
        self.buf.call_label(target);
        Ok(())
    }
}

/// 내장 정수 출력 루틴(`__sn_print_i64`)을 방출한다.
fn emit_print_i64_helper(buf: &mut X64Buf, kind: OutputKind, cc: CallingConv) {
    if kind == OutputKind::WinDll {
        // DLL은 I/O 임포트 0개를 유지하기 위해 no-op 반환
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }

    // 진입 시 rsp % 16 == 8
    // push rbp(0) -> push rdi(8) -> push rsi(0) -> sub rsp, 112(0) : 16바이트 완벽 정렬
    buf.push_reg(Reg::Rbp);
    buf.mov_rr(Reg::Rbp, Reg::Rsp);
    buf.push_reg(Reg::Rdi);
    buf.push_reg(Reg::Rsi);
    buf.sub_rsp_imm32(112);

    // 입력 값(i64)을 Rax로 이동 (Win64: Rcx, SysV64: Rdi)
    buf.mov_rr(Reg::Rax, cc.arg_regs()[0]);
    buf.xor_rr(Reg::Rsi, Reg::Rsi); // sign flag = 0

    let non_neg = buf.new_label();
    buf.cmp_ri32(Reg::Rax, 0);
    buf.jcc_label(Cond::Ge, non_neg);
    buf.mov_ri32_sext(Reg::Rsi, 1);
    buf.neg_r(Reg::Rax);
    buf.bind_label(non_neg);

    // 버퍼: [rbp - 56 .. rbp - 24] (32바이트)
    buf.lea_rm_rbp(Reg::Rdi, -25);
    buf.mov_byte_ptr_rdi_imm8(b'\n');
    buf.dec_rdi();

    let loop_lbl = buf.new_label();
    buf.bind_label(loop_lbl);
    buf.xor_rr(Reg::Rdx, Reg::Rdx);
    buf.mov_ri32_sext(Reg::Rcx, 10);
    buf.div_r(Reg::Rcx); // rax = q, rdx = r
    buf.add_dl_imm8(b'0');
    buf.mov_byte_ptr_rdi_dl();
    buf.dec_rdi();
    buf.test_rr(Reg::Rax, Reg::Rax);
    buf.jcc_label(Cond::Ne, loop_lbl);

    let no_minus = buf.new_label();
    buf.test_rr(Reg::Rsi, Reg::Rsi);
    buf.jcc_label(Cond::E, no_minus);
    buf.mov_byte_ptr_rdi_imm8(b'-');
    buf.dec_rdi();
    buf.bind_label(no_minus);

    buf.add_rdi_imm8(1); // 첫 바이트 주소
    buf.mov_mr_rbp(-72, Reg::Rdi); // ptr 저장
    buf.lea_rm_rbp(Reg::Rax, -24);
    buf.sub_rr(Reg::Rax, Reg::Rdi);
    buf.mov_mr_rbp(-80, Reg::Rax); // len 저장

    match kind {
        OutputKind::WinExe => {
            buf.mov_ri32_sext(Reg::Rcx, WIN32_STD_OUTPUT_HANDLE);
            buf.call_iat("GetStdHandle");
            buf.mov_rr(Reg::Rcx, Reg::Rax); // hFile
            buf.mov_rm_rbp(Reg::Rdx, -72); // lpBuffer
            buf.mov_rm_rbp(Reg::R8, -80); // nNumberOfBytesToWrite
            buf.lea_rm_rbp(Reg::R9, -64); // lpNumberOfBytesWritten
            buf.mov_mr_rsp_imm32(32, 0); // lpOverlapped = NULL
            buf.call_iat("WriteFile");
        }
        OutputKind::LinuxElf => {
            buf.mov_ri64(Reg::Rax, LINUX_SYS_WRITE);
            buf.mov_ri32_sext(Reg::Rdi, 1); // stdout
            buf.mov_rm_rbp(Reg::Rsi, -72); // ptr
            buf.mov_rm_rbp(Reg::Rdx, -80); // len
            buf.syscall();
        }
        OutputKind::WinDll => {}
    }

    buf.xor_rr(Reg::Rax, Reg::Rax);
    buf.add_rsp_imm32(112);
    buf.pop_reg(Reg::Rsi);
    buf.pop_reg(Reg::Rdi);
    buf.pop_reg(Reg::Rbp);
    buf.ret();
}

/// 런타임 시스템 헬퍼 프롤로그 (진입 rsp%16==8 -> sub 128 이후 rsp%16==0)
fn emit_rt_prologue(buf: &mut X64Buf) {
    buf.push_reg(Reg::Rbp);
    buf.mov_rr(Reg::Rbp, Reg::Rsp);
    buf.push_reg(Reg::Rdi);
    buf.push_reg(Reg::Rsi);
    buf.sub_rsp_imm32(128);
}

fn emit_rt_epilogue(buf: &mut X64Buf) {
    buf.add_rsp_imm32(128);
    buf.pop_reg(Reg::Rsi);
    buf.pop_reg(Reg::Rdi);
    buf.pop_reg(Reg::Rbp);
    buf.ret();
}

fn emit_mem_alloc_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.mov_mr_rbp(-24, Reg::Rcx); // size
    buf.call_iat("GetProcessHeap");
    buf.mov_rr(Reg::Rcx, Reg::Rax);
    buf.mov_ri32_sext(Reg::Rdx, WIN32_HEAP_ZERO_MEMORY);
    buf.mov_rm_rbp(Reg::R8, -24);
    buf.call_iat("HeapAlloc");
    emit_rt_epilogue(buf);
}

fn emit_mem_free_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    let done = buf.new_label();
    buf.test_rr(Reg::Rcx, Reg::Rcx);
    buf.jcc_label(Cond::E, done);
    emit_rt_prologue(buf);
    buf.mov_mr_rbp(-24, Reg::Rcx); // ptr
    buf.call_iat("GetProcessHeap");
    buf.mov_rr(Reg::Rcx, Reg::Rax);
    buf.xor_rr(Reg::Rdx, Reg::Rdx);
    buf.mov_rm_rbp(Reg::R8, -24);
    buf.call_iat("HeapFree");
    buf.xor_rr(Reg::Rax, Reg::Rax);
    emit_rt_epilogue(buf);
    buf.bind_label(done);
    buf.xor_rr(Reg::Rax, Reg::Rax);
    buf.ret();
}

fn emit_fs_read_bytes_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.mov_ri32_sext(Reg::Rax, -1);
        buf.ret();
        return;
    }
    let ok_open = buf.new_label();
    let ok_read = buf.new_label();
    let done = buf.new_label();

    emit_rt_prologue(buf);
    buf.mov_mr_rbp(-24, Reg::Rdx); // out_buf
    buf.mov_mr_rbp(-32, Reg::R8); // max_len

    // CreateFileA(path_ptr=rcx, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, FILE_ATTR_NORMAL, 0)
    buf.mov_ri64(Reg::Rdx, WIN32_GENERIC_READ);
    buf.mov_ri32_sext(Reg::R8, WIN32_FILE_SHARE_READ);
    buf.xor_rr(Reg::R9, Reg::R9);
    buf.mov_mr_rsp_imm32(32, WIN32_OPEN_EXISTING);
    buf.mov_mr_rsp_imm32(40, WIN32_FILE_ATTR_NORMAL);
    buf.mov_mr_rsp_imm32(48, 0);
    buf.call_iat("CreateFileA");

    buf.cmp_ri32(Reg::Rax, -1);
    buf.jcc_label(Cond::Ne, ok_open);
    buf.mov_ri32_sext(Reg::Rax, -1);
    buf.jmp_label(done);

    buf.bind_label(ok_open);
    buf.mov_mr_rbp(-40, Reg::Rax); // handle
    buf.xor_rr(Reg::Rax, Reg::Rax);
    buf.mov_mr_rbp(-48, Reg::Rax); // bytes_read = 0

    buf.mov_rm_rbp(Reg::Rcx, -40);
    buf.mov_rm_rbp(Reg::Rdx, -24);
    buf.mov_rm_rbp(Reg::R8, -32);
    buf.lea_rm_rbp(Reg::R9, -48);
    buf.mov_mr_rsp_imm32(32, 0);
    buf.call_iat("ReadFile");
    buf.mov_mr_rbp(-56, Reg::Rax); // read_ok

    buf.mov_rm_rbp(Reg::Rcx, -40);
    buf.call_iat("CloseHandle");

    buf.mov_rm_rbp(Reg::Rax, -56);
    buf.test_rr(Reg::Rax, Reg::Rax);
    buf.jcc_label(Cond::Ne, ok_read);
    buf.mov_ri32_sext(Reg::Rax, -1);
    buf.jmp_label(done);

    buf.bind_label(ok_read);
    buf.mov_rm_rbp(Reg::Rax, -48);
    buf.bind_label(done);
    emit_rt_epilogue(buf);
}

fn emit_fs_write_bytes_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.mov_ri32_sext(Reg::Rax, -1);
        buf.ret();
        return;
    }
    let ok_open = buf.new_label();
    let ok_write = buf.new_label();
    let done = buf.new_label();

    emit_rt_prologue(buf);
    buf.mov_mr_rbp(-24, Reg::Rdx); // buf
    buf.mov_mr_rbp(-32, Reg::R8); // len

    // CreateFileA(path_ptr=rcx, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTR_NORMAL, 0)
    buf.mov_ri64(Reg::Rdx, WIN32_GENERIC_WRITE);
    buf.xor_rr(Reg::R8, Reg::R8);
    buf.xor_rr(Reg::R9, Reg::R9);
    buf.mov_mr_rsp_imm32(32, WIN32_CREATE_ALWAYS);
    buf.mov_mr_rsp_imm32(40, WIN32_FILE_ATTR_NORMAL);
    buf.mov_mr_rsp_imm32(48, 0);
    buf.call_iat("CreateFileA");

    buf.cmp_ri32(Reg::Rax, -1);
    buf.jcc_label(Cond::Ne, ok_open);
    buf.mov_ri32_sext(Reg::Rax, -1);
    buf.jmp_label(done);

    buf.bind_label(ok_open);
    buf.mov_mr_rbp(-40, Reg::Rax); // handle
    buf.xor_rr(Reg::Rax, Reg::Rax);
    buf.mov_mr_rbp(-48, Reg::Rax); // written = 0

    buf.mov_rm_rbp(Reg::Rcx, -40);
    buf.mov_rm_rbp(Reg::Rdx, -24);
    buf.mov_rm_rbp(Reg::R8, -32);
    buf.lea_rm_rbp(Reg::R9, -48);
    buf.mov_mr_rsp_imm32(32, 0);
    buf.call_iat("WriteFile");
    buf.mov_mr_rbp(-56, Reg::Rax); // write_ok

    buf.mov_rm_rbp(Reg::Rcx, -40);
    buf.call_iat("CloseHandle");

    buf.mov_rm_rbp(Reg::Rax, -56);
    buf.test_rr(Reg::Rax, Reg::Rax);
    buf.jcc_label(Cond::Ne, ok_write);
    buf.mov_ri32_sext(Reg::Rax, -1);
    buf.jmp_label(done);

    buf.bind_label(ok_write);
    buf.mov_rm_rbp(Reg::Rax, -48);
    buf.bind_label(done);
    emit_rt_epilogue(buf);
}

fn emit_cli_arg_copy_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.mov_ri32_sext(Reg::Rax, -1);
        buf.ret();
        return;
    }
    let fail = buf.new_label();
    let skip_ws = buf.new_label();
    let ws_inc = buf.new_label();
    let not_ws = buf.new_label();
    let copy_arg = buf.new_label();
    let skip_quoted = buf.new_label();
    let skip_quoted_done = buf.new_label();
    let skip_unquoted = buf.new_label();
    let next_arg = buf.new_label();
    let copy_unquoted = buf.new_label();
    let copy_quoted_loop = buf.new_label();
    let copy_unquoted_loop = buf.new_label();
    let copy_store_q = buf.new_label();
    let copy_store_u = buf.new_label();
    let copy_done = buf.new_label();
    let done = buf.new_label();

    emit_rt_prologue(buf);
    buf.mov_mr_rbp(-24, Reg::Rcx); // arg_idx
    buf.mov_mr_rbp(-32, Reg::Rdx); // out_buf
    buf.mov_mr_rbp(-40, Reg::R8); // max_len

    buf.cmp_ri32(Reg::R8, 1);
    buf.jcc_label(Cond::Le, fail);

    buf.call_iat("GetCommandLineA");
    buf.mov_rr(Reg::Rsi, Reg::Rax);
    buf.xor_rr(Reg::R8, Reg::R8); // cur_idx = 0

    // 공백 건너뛰기
    buf.bind_label(skip_ws);
    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(0);
    buf.jcc_label(Cond::E, fail);
    buf.cmp_al_imm8(b' ');
    buf.jcc_label(Cond::E, ws_inc);
    buf.cmp_al_imm8(b'\t');
    buf.jcc_label(Cond::Ne, not_ws);

    buf.bind_label(ws_inc);
    buf.inc_rsi();
    buf.jmp_label(skip_ws);

    // cur_idx == target 확인
    buf.bind_label(not_ws);
    buf.mov_rm_rbp(Reg::Rax, -24);
    buf.cmp_rr(Reg::R8, Reg::Rax);
    buf.jcc_label(Cond::E, copy_arg);

    // 현재 인자 건너뛰기
    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(b'"');
    buf.jcc_label(Cond::Ne, skip_unquoted);
    buf.inc_rsi();
    buf.bind_label(skip_quoted);
    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(0);
    buf.jcc_label(Cond::E, fail);
    buf.cmp_al_imm8(b'"');
    buf.jcc_label(Cond::E, skip_quoted_done);
    buf.inc_rsi();
    buf.jmp_label(skip_quoted);
    buf.bind_label(skip_quoted_done);
    buf.inc_rsi();
    buf.jmp_label(next_arg);

    buf.bind_label(skip_unquoted);
    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(0);
    buf.jcc_label(Cond::E, next_arg);
    buf.cmp_al_imm8(b' ');
    buf.jcc_label(Cond::E, next_arg);
    buf.cmp_al_imm8(b'\t');
    buf.jcc_label(Cond::E, next_arg);
    buf.inc_rsi();
    buf.jmp_label(skip_unquoted);

    buf.bind_label(next_arg);
    buf.inc_r8();
    buf.jmp_label(skip_ws);

    // 대상 인자 복사
    buf.bind_label(copy_arg);
    buf.mov_rm_rbp(Reg::Rdi, -32);
    buf.mov_rm_rbp(Reg::R9, -40);
    buf.mov_ri32_sext(Reg::Rax, 1);
    buf.sub_rr(Reg::R9, Reg::Rax); // max_copy = max_len - 1
    buf.xor_rr(Reg::R10, Reg::R10); // copied = 0

    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(b'"');
    buf.jcc_label(Cond::Ne, copy_unquoted);
    buf.inc_rsi();

    buf.bind_label(copy_quoted_loop);
    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(0);
    buf.jcc_label(Cond::E, copy_done);
    buf.cmp_al_imm8(b'"');
    buf.jcc_label(Cond::E, copy_done);
    buf.cmp_rr(Reg::R10, Reg::R9);
    buf.jcc_label(Cond::Ge, copy_store_q);
    buf.mov_byte_ptr_rdi_al();
    buf.inc_rdi();
    buf.inc_r10();
    buf.bind_label(copy_store_q);
    buf.inc_rsi();
    buf.jmp_label(copy_quoted_loop);

    buf.bind_label(copy_unquoted);
    buf.bind_label(copy_unquoted_loop);
    buf.movzx_eax_byte_ptr_rsi();
    buf.cmp_al_imm8(0);
    buf.jcc_label(Cond::E, copy_done);
    buf.cmp_al_imm8(b' ');
    buf.jcc_label(Cond::E, copy_done);
    buf.cmp_al_imm8(b'\t');
    buf.jcc_label(Cond::E, copy_done);
    buf.cmp_rr(Reg::R10, Reg::R9);
    buf.jcc_label(Cond::Ge, copy_store_u);
    buf.mov_byte_ptr_rdi_al();
    buf.inc_rdi();
    buf.inc_r10();
    buf.bind_label(copy_store_u);
    buf.inc_rsi();
    buf.jmp_label(copy_unquoted_loop);

    buf.bind_label(copy_done);
    buf.mov_byte_ptr_rdi_imm8(0); // NUL 종료
    buf.mov_rr(Reg::Rax, Reg::R10);
    buf.jmp_label(done);

    buf.bind_label(fail);
    buf.mov_ri32_sext(Reg::Rax, -1);
    buf.bind_label(done);
    emit_rt_epilogue(buf);
}

fn emit_sys_write_buf_helper(buf: &mut X64Buf, kind: OutputKind, cc: CallingConv) {
    if kind == OutputKind::WinDll {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    if kind == OutputKind::WinExe {
        buf.mov_mr_rbp(-24, Reg::Rcx); // buf
        buf.mov_mr_rbp(-32, Reg::Rdx); // len
        buf.mov_ri32_sext(Reg::Rcx, WIN32_STD_OUTPUT_HANDLE);
        buf.call_iat("GetStdHandle");
        buf.mov_rr(Reg::Rcx, Reg::Rax);
        buf.mov_rm_rbp(Reg::Rdx, -24);
        buf.mov_rm_rbp(Reg::R8, -32);
        buf.lea_rm_rbp(Reg::R9, -40);
        buf.mov_mr_rsp_imm32(32, 0);
        buf.call_iat("WriteFile");
    } else {
        let r0 = cc.arg_regs()[0];
        let r1 = cc.arg_regs()[1];
        buf.mov_mr_rbp(-24, r0);
        buf.mov_mr_rbp(-32, r1);
        buf.mov_ri64(Reg::Rax, LINUX_SYS_WRITE);
        buf.mov_ri32_sext(Reg::Rdi, 1);
        buf.mov_rm_rbp(Reg::Rsi, -24);
        buf.mov_rm_rbp(Reg::Rdx, -32);
        buf.syscall();
    }
    emit_rt_epilogue(buf);
}

fn emit_fs_mkdir_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.xor_rr(Reg::Rdx, Reg::Rdx);
    buf.call_iat("CreateDirectoryA");
    emit_rt_epilogue(buf);
}

fn emit_fs_remove_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.call_iat("DeleteFileA");
    emit_rt_epilogue(buf);
}

fn emit_fs_rename_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.mov_ri32_sext(Reg::R8, WIN32_MOVEFILE_REPLACE_EXISTING);
    buf.call_iat("MoveFileExA");
    emit_rt_epilogue(buf);
}

fn emit_proc_run_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.mov_ri32_sext(Reg::Rax, -1);
        buf.ret();
        return;
    }
    let ok_spawn = buf.new_label();
    let done = buf.new_label();

    emit_rt_prologue(buf);
    buf.mov_mr_rbp(-24, Reg::Rcx); // cmd_line_ptr

    // STARTUPINFOA(104B) + PROCESS_INFORMATION(24B) = 128B (0 초기화)
    buf.call_iat("GetProcessHeap");
    buf.mov_rr(Reg::Rcx, Reg::Rax);
    buf.mov_ri32_sext(Reg::Rdx, WIN32_HEAP_ZERO_MEMORY);
    buf.mov_ri32_sext(Reg::R8, 128);
    buf.call_iat("HeapAlloc");
    buf.mov_mr_rbp(-32, Reg::Rax); // si_ptr
    buf.mov_dword_ptr_rax_imm32(WIN32_STARTUPINFOA_SIZE);
    buf.add_ri32(Reg::Rax, WIN32_STARTUPINFOA_SIZE);
    buf.mov_mr_rbp(-40, Reg::Rax); // pi_ptr

    // CreateProcessA(0, cmd, 0, 0, 1, 0, 0, 0, si_ptr, pi_ptr)
    buf.xor_rr(Reg::Rcx, Reg::Rcx);
    buf.mov_rm_rbp(Reg::Rdx, -24);
    buf.xor_rr(Reg::R8, Reg::R8);
    buf.xor_rr(Reg::R9, Reg::R9);
    buf.mov_ri32_sext(Reg::Rax, 1);
    buf.mov_mr_rsp(32, Reg::Rax);
    buf.xor_rr(Reg::Rax, Reg::Rax);
    buf.mov_mr_rsp(40, Reg::Rax);
    buf.mov_mr_rsp(48, Reg::Rax);
    buf.mov_mr_rsp(56, Reg::Rax);
    buf.mov_rm_rbp(Reg::Rax, -32);
    buf.mov_mr_rsp(64, Reg::Rax);
    buf.mov_rm_rbp(Reg::Rax, -40);
    buf.mov_mr_rsp(72, Reg::Rax);
    buf.call_iat("CreateProcessA");

    buf.test_rr(Reg::Rax, Reg::Rax);
    buf.jcc_label(Cond::Ne, ok_spawn);
    buf.mov_ri32_sext(Reg::Rax, -1);
    buf.jmp_label(done);

    buf.bind_label(ok_spawn);
    buf.mov_rm_rbp(Reg::Rax, -40); // pi_ptr
    buf.mov_rax_qword_ptr_rax_disp8(0); // hProcess
    buf.mov_mr_rbp(-48, Reg::Rax);

    buf.mov_rr(Reg::Rcx, Reg::Rax);
    buf.mov_ri32_sext(Reg::Rdx, WIN32_INFINITE);
    buf.call_iat("WaitForSingleObject");

    buf.xor_rr(Reg::Rax, Reg::Rax);
    buf.mov_mr_rbp(-56, Reg::Rax); // exit_code 초기화
    buf.mov_rm_rbp(Reg::Rcx, -48);
    buf.lea_rm_rbp(Reg::Rdx, -56);
    buf.call_iat("GetExitCodeProcess");

    buf.mov_rm_rbp(Reg::Rcx, -48);
    buf.call_iat("CloseHandle");
    buf.mov_rm_rbp(Reg::Rax, -40);
    buf.mov_rax_qword_ptr_rax_disp8(8); // hThread
    buf.mov_rr(Reg::Rcx, Reg::Rax);
    buf.call_iat("CloseHandle");

    buf.mov_rm_rbp(Reg::Rax, -56);
    buf.bind_label(done);
    emit_rt_epilogue(buf);
}

fn emit_sys_time_ms_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.call_iat("GetTickCount64");
    emit_rt_epilogue(buf);
}

fn emit_dll_open_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.call_iat("LoadLibraryA");
    emit_rt_epilogue(buf);
}

fn emit_dll_sym_helper(buf: &mut X64Buf, kind: OutputKind) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    emit_rt_prologue(buf);
    buf.call_iat("GetProcAddress");
    emit_rt_epilogue(buf);
}

fn emit_dll_call_helper(buf: &mut X64Buf, kind: OutputKind, arity: u8) {
    if kind != OutputKind::WinExe {
        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.ret();
        return;
    }
    if arity == 4 {
        // 진입 시 [rsp+40]에 호출자의 5번째 인자(4번째 DLL 인자)가 위치
        buf.mov_rm_rsp(Reg::R10, 40);
    }
    buf.sub_rsp_imm32(40); // rsp%16==8 -> 0 정렬 + 32B 섀도우
    buf.mov_rr(Reg::Rax, Reg::Rcx); // fn_ptr
    if arity >= 1 {
        buf.mov_rr(Reg::Rcx, Reg::Rdx);
    }
    if arity >= 2 {
        buf.mov_rr(Reg::Rdx, Reg::R8);
    }
    if arity >= 3 {
        buf.mov_rr(Reg::R8, Reg::R9);
    }
    if arity == 4 {
        buf.mov_rr(Reg::R9, Reg::R10);
    }
    buf.call_r(Reg::Rax);
    buf.add_rsp_imm32(40);
    buf.ret();
}

/// `MirModule`의 스칼라 함수들을 x86-64 기계어 코드 버퍼로 컴파일한다.
pub fn compile_module(module: &MirModule, kind: OutputKind) -> Result<CompiledCode, String> {
    let cc = match kind {
        OutputKind::WinExe | OutputKind::WinDll => CallingConv::Win64,
        OutputKind::LinuxElf => CallingConv::SysV64,
    };

    // MIR 최적화 패스(인라이닝·상수폴딩·강도축소·CGO·DCE) 선행 적용
    let opt_mod = optimize_module(module);
    let funcs: Vec<&crate::opt::OptFunc> = opt_mod
        .funcs
        .iter()
        .filter(|of| is_compilable_fn(&of.func))
        .collect();
    if funcs.is_empty() {
        return Err("네이티브 x86-64 코드로 컴파일 가능한 스칼라 함수가 없습니다.".to_string());
    }

    if matches!(kind, OutputKind::WinExe | OutputKind::LinuxElf)
        && !funcs.iter().any(|of| of.func.name == "main")
    {
        return Err(
            "네이티브 실행 파일(.exe/ELF)을 빌드하려면 스칼라 반환 'main' 함수가 필요합니다."
                .to_string(),
        );
    }

    let mut buf = X64Buf::new();
    let mut fn_labels: HashMap<String, Label> = HashMap::new();
    for of in &funcs {
        fn_labels.insert(of.func.name.clone(), buf.new_label());
    }
    let rt = RuntimeLabels {
        print_i64: buf.new_label(),
        mem_alloc: buf.new_label(),
        mem_free: buf.new_label(),
        fs_read_bytes: buf.new_label(),
        fs_write_bytes: buf.new_label(),
        cli_arg_copy: buf.new_label(),
        sys_write_buf: buf.new_label(),
        fs_mkdir: buf.new_label(),
        fs_remove: buf.new_label(),
        fs_rename: buf.new_label(),
        proc_run: buf.new_label(),
        sys_time_ms: buf.new_label(),
        dll_open: buf.new_label(),
        dll_sym: buf.new_label(),
        dll_call0: buf.new_label(),
        dll_call1: buf.new_label(),
        dll_call2: buf.new_label(),
        dll_call3: buf.new_label(),
        dll_call4: buf.new_label(),
    };

    // 오프셋 0: 엔트리 스텁
    match kind {
        OutputKind::WinExe => {
            let main_lbl = fn_labels["main"];
            buf.sub_rsp_imm32(40); // 진입 rsp%16==8 -> 16바이트 정렬 + 32바이트 섀도우
            buf.call_label(main_lbl);
            buf.mov_rr(Reg::Rcx, Reg::Rax);
            buf.call_iat("ExitProcess");
            buf.ud2();
        }
        OutputKind::WinDll => {
            // DllMain(hinst, reason, reserved) -> TRUE(1)
            buf.mov_ri32_sext(Reg::Rax, 1);
            buf.ret();
        }
        OutputKind::LinuxElf => {
            let main_lbl = fn_labels["main"];
            buf.and_rsp_imm8(-16);
            buf.call_label(main_lbl);
            buf.mov_rr(Reg::Rdi, Reg::Rax);
            buf.mov_ri64(Reg::Rax, LINUX_SYS_EXIT);
            buf.syscall();
        }
    }

    // 내장 런타임 헬퍼 방출
    buf.bind_label(rt.print_i64);
    let _ = RUNTIME_PRINT_I64_SYM;
    emit_print_i64_helper(&mut buf, kind, cc);
    buf.bind_label(rt.mem_alloc);
    emit_mem_alloc_helper(&mut buf, kind);
    buf.bind_label(rt.mem_free);
    emit_mem_free_helper(&mut buf, kind);
    buf.bind_label(rt.fs_read_bytes);
    emit_fs_read_bytes_helper(&mut buf, kind);
    buf.bind_label(rt.fs_write_bytes);
    emit_fs_write_bytes_helper(&mut buf, kind);
    buf.bind_label(rt.cli_arg_copy);
    emit_cli_arg_copy_helper(&mut buf, kind);
    buf.bind_label(rt.sys_write_buf);
    emit_sys_write_buf_helper(&mut buf, kind, cc);
    buf.bind_label(rt.fs_mkdir);
    emit_fs_mkdir_helper(&mut buf, kind);
    buf.bind_label(rt.fs_remove);
    emit_fs_remove_helper(&mut buf, kind);
    buf.bind_label(rt.fs_rename);
    emit_fs_rename_helper(&mut buf, kind);
    buf.bind_label(rt.proc_run);
    emit_proc_run_helper(&mut buf, kind);
    buf.bind_label(rt.sys_time_ms);
    emit_sys_time_ms_helper(&mut buf, kind);
    buf.bind_label(rt.dll_open);
    emit_dll_open_helper(&mut buf, kind);
    buf.bind_label(rt.dll_sym);
    emit_dll_sym_helper(&mut buf, kind);
    buf.bind_label(rt.dll_call0);
    emit_dll_call_helper(&mut buf, kind, 0);
    buf.bind_label(rt.dll_call1);
    emit_dll_call_helper(&mut buf, kind, 1);
    buf.bind_label(rt.dll_call2);
    emit_dll_call_helper(&mut buf, kind, 2);
    buf.bind_label(rt.dll_call3);
    emit_dll_call_helper(&mut buf, kind, 3);
    buf.bind_label(rt.dll_call4);
    emit_dll_call_helper(&mut buf, kind, 4);

    // 사용자 함수 방출 (핫 변수 Callee-Saved 레지스터 할당 + TCO)
    let reg_pool: &[Reg] = match cc {
        CallingConv::Win64 => &[Reg::Rbx, Reg::R12, Reg::R13, Reg::R14, Reg::R15, Reg::Rdi, Reg::Rsi],
        CallingConv::SysV64 => &[Reg::Rbx, Reg::R12, Reg::R13, Reg::R14, Reg::R15],
    };
    let mut exports = Vec::new();
    for of in &funcs {
        let f = &of.func;
        let lbl = fn_labels[&f.name];
        buf.bind_label(lbl);
        let offset = buf.pos() as u32;
        if f.is_pub {
            exports.push((f.name.clone(), offset));
        }

        let mut locals: Vec<String> = f.params.iter().map(|p| p.name.clone()).collect();
        let mut max_temp = 0usize;
        let mut max_call_args = 0usize;
        collect_locals_and_stats(&f.body, &mut locals, &mut max_temp, &mut max_call_args);

        // 루프 가중 빈도 기반 레지스터 할당 (동률 시 이름순 정렬로 100% 결정론 보장)
        let mut freq: HashMap<String, u64> = HashMap::new();
        for p in &f.params {
            *freq.entry(p.name.clone()).or_insert(0) += 1;
        }
        collect_var_freq_stmts(&f.body, 1, &mut freq);

        let mut ranked = locals.clone();
        ranked.sort_by(|a, b| {
            let fa = freq.get(a).copied().unwrap_or(0);
            let fb = freq.get(b).copied().unwrap_or(0);
            fb.cmp(&fa).then_with(|| a.cmp(b))
        });

        let mut var_locs: HashMap<String, VarLoc> = HashMap::new();
        let mut saved_regs: Vec<Reg> = Vec::new();
        let mut stack_local_count = 0usize;

        for (rank_idx, name) in ranked.iter().enumerate() {
            if rank_idx < reg_pool.len() {
                let r = reg_pool[rank_idx];
                var_locs.insert(name.clone(), VarLoc::Reg(r));
                saved_regs.push(r);
            } else {
                stack_local_count += 1;
                let slot_idx = reg_pool.len() + stack_local_count;
                var_locs.insert(name.clone(), VarLoc::Stack(-8 * (slot_idx as i32)));
            }
        }

        // 여유 Callee-Saved 레지스터를 복합식 보존 및 루프 매직 곱셈용으로 예약
        let mut next_spare = saved_regs.len();
        let call_tmp_reg = if next_spare < reg_pool.len() {
            let r = reg_pool[next_spare];
            next_spare += 1;
            saved_regs.push(r);
            Some(r)
        } else {
            None
        };
        let magic_reg_pool = if next_spare < reg_pool.len() && has_loop_div_candidate(&f.body, &of.non_zero_vars) {
            let r = reg_pool[next_spare];
            saved_regs.push(r);
            Some(r)
        } else {
            None
        };

        let saved_count = saved_regs.len();
        let temp_base_idx = reg_pool.len() + stack_local_count;
        let regs = cc.arg_regs();
        let has_any_call = stmts_have_any_call(&f.body);
        let frameless = stack_local_count == 0
            && f.params.len() <= regs.len()
            && max_call_args <= 1
            && !stmts_need_rbp(&f.body, &f.name, f.params.len(), &var_locs, call_tmp_reg.is_some());
        let frameless_sub = if !has_any_call {
            0
        } else {
            let need_align_pad = if saved_count.is_multiple_of(2) { 8 } else { 0 };
            cc.shadow_space() + need_align_pad
        };
        let extra_stack_args = max_call_args.saturating_sub(regs.len()) as i32;
        let total_slots = temp_base_idx + max_temp + 4;
        let var_bytes = (total_slots as i32) * 8;
        let call_area = cc.shadow_space() + extra_stack_args * 8;
        let frame_size = align_up_i32((var_bytes + call_area).max(32), STACK_ALIGNMENT);

        let body_start = buf.new_label();
        let epilogue = buf.new_label();
        let param_names: Vec<String> = f.params.iter().map(|p| p.name.clone()).collect();

        // Shrink-Wrapping: 단일 파라미터 함수의 기저 조건이 프롤로그 없이 즉시 반환되면 선행 검사
        let mut shrink_sext_param0 = false;
        if f.params.len() == 1 {
            if let Some(MirStmt::If {
                cond: MirExpr::Binary(MirBinOp::Le, l, r),
                then_body,
                else_body,
            }) = f.body.first()
            {
                if else_body.is_empty()
                    && then_body.len() == 1
                    && matches!(l.as_ref(), MirExpr::Var(vn) if vn == &f.params[0].name)
                {
                    if let MirExpr::Int(bound) = r.as_ref() {
                        if *bound >= i32::MIN as i64 && *bound <= i32::MAX as i64 {
                            let ret_kind = match &then_body[0] {
                                MirStmt::Return(Some(MirExpr::Var(vn))) if vn == &f.params[0].name => Some(None),
                                MirStmt::Return(Some(MirExpr::Int(k))) if *k >= i32::MIN as i64 && *k <= i32::MAX as i64 => Some(Some(*k as i32)),
                                _ => None,
                            };
                            if let Some(rk) = ret_kind {
                                let after_fast = buf.new_label();
                                let r0 = regs[0];
                                if matches!(f.params[0].ty.unwrap_security(), MirType::I32) {
                                    buf.movsxd_rr(r0, r0);
                                    shrink_sext_param0 = true;
                                }
                                buf.cmp_ri32(r0, *bound as i32);
                                buf.jcc_label(Cond::G, after_fast);
                                match rk {
                                    None => buf.mov_rr(Reg::Rax, r0),
                                    Some(0) => buf.xor_rr(Reg::Rax, Reg::Rax),
                                    Some(k) => buf.mov_ri32_sext(Reg::Rax, k),
                                }
                                buf.ret();
                                buf.bind_label(after_fast);
                            }
                        }
                    }
                }
            }
        }

        // 프롤로그 (보수적 Frameless 모드 또는 본문 중 RSP 불변 rbp 프레임)
        if frameless {
            for &sr in &saved_regs {
                buf.push_reg(sr);
            }
            if frameless_sub > 0 {
                buf.sub_rsp_imm32(frameless_sub);
            }
        } else {
            buf.push_reg(Reg::Rbp);
            buf.mov_rr(Reg::Rbp, Reg::Rsp);
            buf.sub_rsp_imm32(frame_size);

            // 할당된 Callee-Saved 레지스터 보존
            for (idx, &sr) in saved_regs.iter().enumerate() {
                buf.mov_mr_rbp(-8 * ((idx + 1) as i32), sr);
            }
        }

        // 파라미터 수신 및 i32 부호 확장 (`bun:ffi` 상위 32비트 오염 방지, Shrink-Wrap 중복 생략)
        let incoming_base = cc.incoming_stack_base();
        for (i, p) in f.params.iter().enumerate() {
            let dst_loc = var_locs[&p.name];
            let reg = if i < regs.len() {
                regs[i]
            } else {
                let src_disp = incoming_base + ((i - regs.len()) as i32) * 8;
                buf.mov_rm_rbp(Reg::Rax, src_disp);
                Reg::Rax
            };
            if matches!(p.ty.unwrap_security(), MirType::I32) && !(i == 0 && shrink_sext_param0) {
                buf.movsxd_rr(reg, reg);
            }
            match dst_loc {
                VarLoc::Reg(dr) => {
                    if dr != reg {
                        buf.mov_rr(dr, reg);
                    }
                }
                VarLoc::Stack(disp) => buf.mov_mr_rbp(disp, reg),
            }
        }

        // TCO 점프 타깃
        buf.bind_label(body_start);

        {
            let mut gen = FnGen {
                buf: &mut buf,
                cc,
                fn_name: &f.name,
                param_names: &param_names,
                body_start,
                fn_labels: &fn_labels,
                rt,
                var_locs: &var_locs,
                non_zero_vars: &of.non_zero_vars,
                call_tmp_reg,
                call_tmp_in_use: false,
                scratch_depth: 0,
                magic_reg_pool,
                magic_div: None,
                temp_base_idx,
                temp_depth: 0,
                epilogue,
                loop_labels: Vec::new(),
            };
            for st in &f.body {
                gen.emit_stmt(st)?;
            }
        }

        buf.xor_rr(Reg::Rax, Reg::Rax);
        buf.bind_label(epilogue);
        if frameless {
            if frameless_sub > 0 {
                buf.add_rsp_imm32(frameless_sub);
            }
            for &sr in saved_regs.iter().rev() {
                buf.pop_reg(sr);
            }
            buf.ret();
        } else {
            // 할당된 Callee-Saved 레지스터 복원
            for (idx, &reg) in saved_regs.iter().enumerate().take(saved_count) {
                buf.mov_rm_rbp(reg, -8 * ((idx + 1) as i32));
            }
            buf.add_rsp_imm32(frame_size);
            buf.pop_reg(Reg::Rbp);
            buf.ret();
        }
    }

    if kind == OutputKind::WinDll && exports.is_empty() {
        return Err("DLL로 내보낼 수 있는 공개(pub) 스칼라 함수가 없습니다.".to_string());
    }

    buf.patch_labels()?;
    Ok(CompiledCode {
        bytes: buf.code,
        iat_relocs: buf.iat_relocs,
        exports,
    })
}
