//! Synapse Lang WebAssembly 1.0 플레이그라운드 코어 (`sn-playground-wasm`)
//! - 외부 크레이트 0개 (순수 Rust `std` -> `wasm32-unknown-unknown`)
//! - 브라우저 선형 메모리 C-ABI: `sn_alloc`, `sn_dealloc`, `sn_execute`, `sn_result_ptr`, `sn_result_len`

pub mod ast;
pub mod config;
pub mod json;
pub mod lexer;
pub mod parser;
pub mod preprocess;
pub mod verify;
pub mod vm;

use std::cell::RefCell;

use config::{DEFAULT_MAX_STEPS, MAX_ALLOWED_STEPS};
use json::serialize_response;
use lexer::tokenize;
use parser::Parser;
use preprocess::expand_cfg;
use verify::verify_program;
use vm::SandboxVm;

thread_local! {
    static LAST_RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// 소스 문자열을 검증(`mode=1`)하거나 검증 후 WASM 샌드박스 VM으로 실행(`mode=0`)해 JSON 문자열로 반환한다.
pub fn execute_source(source: &str, mode: u32, flags: u32, max_steps: u64) -> String {
    let forbid_unsafe = (flags & 1) != 0;
    let leak_fail = (flags & 2) != 0;
    let mode_label = if mode == 1 { "verify" } else { "run" };

    let expanded = expand_cfg(source);
    let tokens = match tokenize(&expanded) {
        Ok(t) => t,
        Err(diag) => {
            return serialize_response(false, mode_label, 5, 0, "", &[diag], None, None, 0);
        }
    };

    let mut parser = Parser::new(tokens);
    let prog = match parser.parse_program() {
        Ok(p) => p,
        Err(diag) => {
            return serialize_response(false, mode_label, 6, 0, "", &[diag], None, None, 0);
        }
    };

    let fn_count = prog.functions.len();
    let diags = verify_program(&prog, forbid_unsafe);
    if !diags.is_empty() {
        return serialize_response(false, mode_label, 7, 0, "", &diags, None, None, fn_count);
    }

    if mode == 1 {
        return serialize_response(true, "verify", 0, 0, "", &[], None, None, fn_count);
    }

    let step_budget = if max_steps == 0 {
        DEFAULT_MAX_STEPS
    } else {
        max_steps.clamp(1_000, MAX_ALLOWED_STEPS)
    };
    let vm = SandboxVm::new(&prog, step_budget);
    let outcome = vm.run(&prog, leak_fail);
    let ok = outcome.trap.is_none();

    serialize_response(
        ok,
        "run",
        outcome.exit_code,
        outcome.return_value,
        &outcome.stdout,
        &[],
        outcome.trap.as_ref(),
        Some(&outcome.stats),
        fn_count,
    )
}

#[no_mangle]
pub extern "C" fn sn_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[no_mangle]
pub extern "C" fn sn_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len);
        }
    }
}

#[no_mangle]
pub extern "C" fn sn_execute(
    src_ptr: *const u8,
    src_len: usize,
    mode: u32,
    flags: u32,
    max_steps: u32,
) -> u32 {
    let source = if src_ptr.is_null() || src_len == 0 {
        ""
    } else {
        let slice = unsafe { std::slice::from_raw_parts(src_ptr, src_len) };
        std::str::from_utf8(slice).unwrap_or("")
    };

    let json = execute_source(source, mode, flags, max_steps as u64);
    let ok = json.contains("\"ok\":true");
    LAST_RESULT.with(|cell| {
        *cell.borrow_mut() = json.into_bytes();
    });
    if ok { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn sn_result_ptr() -> *const u8 {
    LAST_RESULT.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn sn_result_len() -> usize {
    LAST_RESULT.with(|cell| cell.borrow().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dual_cfg_and_tco_closures() {
        let src = r#"
#[cfg(vm)]
fn engine_id() -> i64 effects { pure } { return 2; }
#[cfg(aot)]
fn engine_id() -> i64 effects { pure } { return 1; }

fn tail_sum(n: i64, acc: i64) -> i64 effects { pure } {
  if n <= 0 { return acc; }
  return tail_sum(n - 1, acc + n);
}

pub fn main() -> i64 effects { io, pure } {
  let factor = 10;
  let bias = 7;
  let affine = |a, b| a * factor + b + bias;
  assert(engine_id() == 2);
  assert(tail_sum(50000, 0) == 1250025000);
  print_i64(affine(3, 5));
  return 0;
}
"#;
        let out = execute_source(src, 0, 3, 500_000);
        assert!(out.contains("\"ok\":true"), "out={out}");
        assert!(out.contains("\"stdout\":\"42\\n\""), "out={out}");
    }

    #[test]
    fn test_static_secret_and_frozen_island_guards() {
        let secret_leak = r#"
fn leak(token: Secret<i64>) -> i64 effects { io } {
  print_i64(token);
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(999); }
"#;
        let out1 = execute_source(secret_leak, 1, 1, 0);
        assert!(out1.contains("\"code\":\"E82\""), "out1={out1}");

        let frozen_mut = r#"
use std.island;
pub fn main() -> i64 effects { mem } {
  let isl = island_new(4096);
  freeze(isl);
  let bad = island_alloc(isl, 16);
  return bad;
}
"#;
        let out2 = execute_source(frozen_mut, 1, 1, 0);
        assert!(out2.contains("\"code\":\"E91\""), "out2={out2}");
    }

    #[test]
    fn test_sandbox_uaf_and_leak_traps() {
        let uaf = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(16);
  mem_free(p);
  return mem_get_i64(p, 0);
}
"#;
        let out_uaf = execute_source(uaf, 0, 3, 100_000);
        assert!(out_uaf.contains("\"exitCode\":107"), "out_uaf={out_uaf}");
        assert!(out_uaf.contains("E_VM_UAF"), "out_uaf={out_uaf}");

        let leak = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(32);
  mem_set_i64(p, 0, 1);
  return 0;
}
"#;
        let out_leak = execute_source(leak, 0, 3, 100_000);
        assert!(out_leak.contains("\"exitCode\":111"), "out_leak={out_leak}");
        assert!(out_leak.contains("E_VM_LEAK"), "out_leak={out_leak}");
    }

    #[test]
    fn test_own_island_and_enum_match() {
        let src = r#"
use std.island;
enum Cmd { Idle, Add(i64, i64) }
pub fn main() -> i64 effects { io, mem } {
  let isl = island_new(4096);
  let a = island_alloc(isl, 24);
  mem_set_i64(a, 0, 100);
  freeze(isl);
  let mut res = 0;
  match Cmd::Add(mem_get_i64(a, 0), 23) {
    Cmd::Idle => { res = 0; },
    Cmd::Add(x, y) => { res = x + y; },
  }
  island_share_release(isl);
  print_i64(res);
  return 0;
}
"#;
        let out = execute_source(src, 0, 3, 100_000);
        assert!(out.contains("\"ok\":true"), "out={out}");
        assert!(out.contains("\"stdout\":\"123\\n\""), "out={out}");
    }
}
