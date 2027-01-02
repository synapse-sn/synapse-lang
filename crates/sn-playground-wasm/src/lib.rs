//! Synapse Lang WebAssembly 1.0 플레이그라운드 코어 (`sn-playground-wasm`)
//! - 외부 크레이트 0개 (순수 Rust `std` -> `wasm32-unknown-unknown`)
//! - 브라우저 선형 메모리 C-ABI: `sn_alloc`, `sn_dealloc`, `sn_execute`, `sn_result_ptr`, `sn_result_len`

pub mod ast;
pub mod builtins_v55;
pub mod config;
pub mod json;
pub mod lexer;
pub mod parser;
pub mod preprocess;
pub mod v8_compat;
pub mod verify;
pub mod vm;

use std::cell::RefCell;

use ast::Diagnostic;
use config::{DEFAULT_MAX_STEPS, ERR_PARSE, MAX_ALLOWED_STEPS, MAX_SOURCE_BYTES};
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

    if source.len() > MAX_SOURCE_BYTES {
        let diag = Diagnostic {
            code: ERR_PARSE.to_string(),
            id: "E_SOURCE_TOO_LARGE".to_string(),
            line: 1,
            col: 1,
            message: format!("소스 크기({}B)가 플레이그라운드 허용 상한({}B)을 초과했습니다.", source.len(), MAX_SOURCE_BYTES),
            fix: "코드 크기를 줄이거나 로컬 CLI(snc)에서 실행하세요.".to_string(),
        };
        return serialize_response(false, mode_label, 6, 0, "", &[diag], None, None, None, 0);
    }

    let expanded_cfg = match expand_cfg(source) {
        Ok(s) => s,
        Err(diag) => {
            return serialize_response(false, mode_label, 6, 0, "", &[diag], None, None, None, 0);
        }
    };
    let expanded_v55 = match preprocess::expand_v55_sugar(&expanded_cfg) {
        Ok(s) => s,
        Err(diag) => {
            return serialize_response(false, mode_label, 6, 0, "", &[diag], None, None, None, 0);
        }
    };
    let expanded = match v8_compat::check_and_expand_v8(&expanded_v55) {
        Ok(s) => s,
        Err(diags) => {
            return serialize_response(false, mode_label, 7, 0, "", &diags, None, None, None, 0);
        }
    };
    let tokens = match tokenize(&expanded) {
        Ok(t) => t,
        Err(diag) => {
            return serialize_response(false, mode_label, 5, 0, "", &[diag], None, None, None, 0);
        }
    };

    let mut parser = Parser::new(tokens);
    let prog = match parser.parse_program() {
        Ok(p) => p,
        Err(diag) => {
            return serialize_response(false, mode_label, 6, 0, "", &[diag], None, None, None, 0);
        }
    };

    let fn_count = prog.functions.len();
    let diags = verify_program(&prog, forbid_unsafe);
    if !diags.is_empty() {
        return serialize_response(false, mode_label, 7, 0, "", &diags, None, None, None, fn_count);
    }

    if mode == 1 {
        return serialize_response(true, "verify", 0, 0, "", &[], None, None, None, fn_count);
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
        outcome.smt_witness.as_ref(),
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

/// # Safety
/// 호출자는 `ptr`가 이전에 `sn_alloc(len)`으로 할당된 유효한 포인터이며 중복 해제되지 않았음을 보장해야 합니다.
#[no_mangle]
pub unsafe extern "C" fn sn_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len);
        }
    }
}

/// # Safety
/// 호출자는 `src_ptr`가 `src_len` 바이트 길이의 읽기 가능한 연속 메모리를 가리킴을 보장해야 합니다.
#[no_mangle]
pub unsafe extern "C" fn sn_execute(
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

    #[test]
    fn test_closure_forbid_unsafe_blocked() {
        let src = r#"
pub fn main() -> i64 effects { pure } {
  let f = |x| {
    unsafe {
      return x + 1;
    }
  };
  return f(41);
}
"#;
        let out = execute_source(src, 1, 1, 0);
        assert!(out.contains("\"ok\":false"), "out={out}");
        assert!(out.contains("\"code\":\"E86\""), "out={out}");

        // 중첩 클로저 내부의 unsafe 블록도 차단되어야 한다.
        let nested = r#"
pub fn main() -> i64 effects { pure } {
  let f = || {
    let g = || {
      unsafe { return 7; }
    };
    return g();
  };
  return f();
}
"#;
        let out2 = execute_source(nested, 1, 1, 0);
        assert!(out2.contains("\"ok\":false"), "out2={out2}");
        assert!(out2.contains("\"code\":\"E86\""), "out2={out2}");
    }

    #[test]
    fn test_closure_secret_tainted_effect_frozen_blocked() {
        // 1) 캡처된 Secret 출력 유출 차단 (E82)
        let secret_cap = r#"
fn leak(token: Secret<i64>) -> i64 effects { io } {
  let f = || { print_i64(token); };
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(99); }
"#;
        let out1 = execute_source(secret_cap, 1, 1, 0);
        assert!(out1.contains("\"code\":\"E82\""), "out1={out1}");

        // 2) 클로저 타입 명시 Secret 파라미터 유출 차단 (E82)
        let secret_param = r#"
pub fn main() -> i64 effects { io } {
  let f = |tok: Secret<i64>| { print_i64(tok); };
  return 0;
}
"#;
        let out2 = execute_source(secret_param, 1, 1, 0);
        assert!(out2.contains("\"code\":\"E82\""), "out2={out2}");

        // 3) 클로저 인자 전달 및 반환 경유 Secret 유출 차단 (E82)
        let secret_call = r#"
fn leak(token: Secret<i64>) -> i64 effects { io } {
  let f = |x| { print_i64(x); };
  f(token);
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(7); }
"#;
        let out3 = execute_source(secret_call, 1, 1, 0);
        assert!(out3.contains("\"code\":\"E82\""), "out3={out3}");

        let secret_ret = r#"
fn leak(token: Secret<i64>) -> i64 effects { io } {
  let f = || token;
  print_i64(f());
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(7); }
"#;
        let out4 = execute_source(secret_ret, 1, 1, 0);
        assert!(out4.contains("\"code\":\"E82\""), "out4={out4}");

        // 3b) 즉시 호출 클로저(IIFE) 및 항등 클로저 경유 Secret 유출 차단 (E82)
        let secret_iife = r#"
fn leak(token: Secret<i64>) -> i64 effects { io } {
  (|x| print_i64(x))(token);
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(7); }
"#;
        let out4b = execute_source(secret_iife, 1, 1, 0);
        assert!(out4b.contains("\"code\":\"E82\""), "out4b={out4b}");

        let secret_id = r#"
fn leak(token: Secret<i64>) -> i64 effects { io } {
  let id = |x| x;
  print_i64(id(token));
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(7); }
"#;
        let out4c = execute_source(secret_id, 1, 1, 0);
        assert!(out4c.contains("\"code\":\"E82\""), "out4c={out4c}");

        // 4) 클로저 내부 Tainted 싱크 및 Trusted 대입 차단 (E81)
        let taint_cap = r#"
fn bad(raw: Tainted<i64>) -> i64 effects { mem } {
  let f = || { return mem_alloc(raw); };
  return f();
}
pub fn main() -> i64 effects { mem } { return bad(16); }
"#;
        let out5 = execute_source(taint_cap, 1, 1, 0);
        assert!(out5.contains("\"code\":\"E81\""), "out5={out5}");

        let taint_param = r#"
pub fn main() -> i64 effects { pure } {
  let f = |raw: Tainted<i64>| {
    let ok: Trusted<i64> = raw;
    return ok;
  };
  return 0;
}
"#;
        let out6 = execute_source(taint_param, 1, 1, 0);
        assert!(out6.contains("\"code\":\"E81\""), "out6={out6}");

        // 5) 클로저 내부 이펙트 위반 차단 (E47, E92)
        let eff_io = r#"
pub fn main() -> i64 effects { pure } {
  let f = || { print_i64(1); };
  return 0;
}
"#;
        let out7 = execute_source(eff_io, 1, 1, 0);
        assert!(out7.contains("\"code\":\"E47\""), "out7={out7}");

        let eff_gc = r#"
pub fn main() -> i64 effects { mem } {
  let f = || { return cslab_new(8, 16); };
  return 0;
}
"#;
        let out8 = execute_source(eff_gc, 1, 1, 0);
        assert!(out8.contains("\"code\":\"E92\""), "out8={out8}");

        // 6) 클로저 내부 동결 아일랜드 변조 차단 (E91 — 정의 전 동결 및 호출 전 동결 모두)
        let frozen_before = r#"
pub fn main() -> i64 effects { mem } {
  let isl = island_new(4096);
  freeze(isl);
  let f = || { return island_alloc(isl, 16); };
  return 0;
}
"#;
        let out9 = execute_source(frozen_before, 1, 1, 0);
        assert!(out9.contains("\"code\":\"E91\""), "out9={out9}");

        let frozen_after = r#"
pub fn main() -> i64 effects { mem } {
  let isl = island_new(4096);
  let f = || { return island_alloc(isl, 16); };
  freeze(isl);
  return f();
}
"#;
        let out10 = execute_source(frozen_after, 1, 1, 0);
        assert!(out10.contains("\"code\":\"E91\""), "out10={out10}");
    }

    #[test]
    fn test_if_expr_forbid_unsafe_and_enum_exhaustive_blocked() {
        let unsafe_if = r#"
pub fn main() -> i64 effects { pure } {
  let v = if true { unsafe { 1 } } else { 0 };
  return v;
}
"#;
        let out1 = execute_source(unsafe_if, 1, 1, 0);
        assert!(out1.contains("\"ok\":false"), "out1={out1}");
        assert!(out1.contains("\"code\":\"E86\""), "out1={out1}");

        let non_exhaustive_if = r#"
enum Mode { Fast, Safe }
pub fn main() -> i64 effects { pure } {
  let v = if true {
    match Mode::Fast {
      Mode::Fast => { 1 }
    }
    1
  } else {
    0
  };
  return v;
}
"#;
        let out2 = execute_source(non_exhaustive_if, 1, 1, 0);
        assert!(out2.contains("\"ok\":false"), "out2={out2}");
        assert!(out2.contains("\"code\":\"E83\""), "out2={out2}");

        let secret_if = r#"
fn leak(tok: Secret<i64>) -> i64 effects { io } {
  let v = if true { tok } else { 0 };
  print_i64(v);
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(5); }
"#;
        let out3 = execute_source(secret_if, 1, 1, 0);
        assert!(out3.contains("\"code\":\"E82\""), "out3={out3}");
    }

    #[test]
    fn test_vm_resolve_slot_cross_slot_and_wraparound_blocked() {
        // 1) 정방향 1 MiB 타 슬롯 교차 읽기 차단
        let cross_fwd = r#"
pub fn main() -> i64 effects { mem } {
  let p0 = mem_alloc(16);
  let p1 = mem_alloc(16);
  mem_set_i64(p1, 0, 777);
  let stolen = mem_get_i64(p0, 131072);
  mem_free(p0);
  mem_free(p1);
  return stolen;
}
"#;
        let out1 = execute_source(cross_fwd, 0, 3, 100_000);
        assert!(out1.contains("\"exitCode\":109"), "out1={out1}");
        assert!(out1.contains("E_VM_OOB"), "out1={out1}");

        // 2) 역방향 1 MiB 타 슬롯 교차 쓰기 차단
        let cross_bwd = r#"
pub fn main() -> i64 effects { mem } {
  let p0 = mem_alloc(16);
  let p1 = mem_alloc(16);
  mem_set_i64(p1, -131072, 999);
  mem_free(p0);
  mem_free(p1);
  return 0;
}
"#;
        let out2 = execute_source(cross_bwd, 0, 3, 100_000);
        assert!(out2.contains("\"exitCode\":109"), "out2={out2}");
        assert!(out2.contains("E_VM_OOB"), "out2={out2}");

        // 3) 인덱스 * 8 오버플로 차단
        let scale_ovf = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(16);
  let v = mem_get_i64(p, 0x2000000000000000);
  mem_free(p);
  return v;
}
"#;
        let out3 = execute_source(scale_ovf, 0, 3, 100_000);
        assert!(out3.contains("\"exitCode\":109"), "out3={out3}");
        assert!(out3.contains("E_VM_OOB"), "out3={out3}");

        // 4) addr + byte_off 오버플로 차단
        let add_ovf = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(16);
  let v = mem_get_u8(p, 0x7fffffffffffffff);
  mem_free(p);
  return v;
}
"#;
        let out4 = execute_source(add_ovf, 0, 3, 100_000);
        assert!(out4.contains("\"exitCode\":109"), "out4={out4}");
        assert!(out4.contains("E_VM_OOB"), "out4={out4}");

        // 5) wasm32 32비트 슬롯 랩어라운드 주소(HEAP_BASE_ADDR + (1<<32)*1MiB) 차단
        let wrap32 = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(16);
  let forged = 0x0010000010000000;
  let v = mem_get_u8(forged, 0);
  mem_free(p);
  return v;
}
"#;
        let out5 = execute_source(wrap32, 0, 3, 100_000);
        assert!(out5.contains("\"exitCode\":109"), "out5={out5}");
        assert!(out5.contains("E_VM_OOB"), "out5={out5}");

        // 6) 동일 슬롯 내부 정상 포인터 오프셋 연산은 계속 허용되어야 한다.
        let valid_in_slot = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(16);
  let p2 = p + 8;
  mem_set_i64(p2, 0, 1234);
  let v = mem_get_i64(p, 1);
  assert(v == 1234);
  mem_free(p);
  return 0;
}
"#;
        let out6 = execute_source(valid_in_slot, 0, 3, 100_000);
        assert!(out6.contains("\"ok\":true"), "out6={out6}");
    }

    #[test]
    fn test_vm_frozen_island_mem_set_denied() {
        let write_i64 = r#"
pub fn main() -> i64 effects { mem } {
  let isl = island_new(4096);
  let p = island_alloc(isl, 16);
  mem_set_i64(p, 0, 42);
  freeze(isl);
  mem_set_i64(p, 0, 99);
  return 0;
}
"#;
        let out1 = execute_source(write_i64, 0, 3, 100_000);
        assert!(out1.contains("\"exitCode\":112"), "out1={out1}");
        assert!(out1.contains("E_VM_FROZEN_WRITE"), "out1={out1}");

        let write_u8 = r#"
pub fn main() -> i64 effects { mem } {
  let isl = island_new(4096);
  let p = island_alloc(isl, 16);
  freeze(isl);
  mem_set_u8(p, 0, 1);
  return 0;
}
"#;
        let out2 = execute_source(write_u8, 0, 3, 100_000);
        assert!(out2.contains("\"exitCode\":112"), "out2={out2}");
        assert!(out2.contains("E_VM_FROZEN_WRITE"), "out2={out2}");

        let write_f64 = r#"
pub fn main() -> i64 effects { mem } {
  let isl = island_new(4096);
  let p = island_alloc(isl, 16);
  freeze(isl);
  mem_set_f64(p, 0, 3.14);
  return 0;
}
"#;
        let out3 = execute_source(write_f64, 0, 3, 100_000);
        assert!(out3.contains("\"exitCode\":112"), "out3={out3}");
        assert!(out3.contains("E_VM_FROZEN_WRITE"), "out3={out3}");
    }

    #[test]
    fn test_vm_oom_array_closure_and_cslab_budget() {
        // 1) Value::Array 지수 복제 차단 (E_VM_OOM)
        let exp_arr = r#"
pub fn main() -> i64 effects { pure } {
  let mut a = [1, 2, 3, 4];
  let mut i = 0;
  while i < 25 {
    a = [a, a];
    i = i + 1;
  }
  return 0;
}
"#;
        let out1 = execute_source(exp_arr, 0, 3, 200_000);
        assert!(out1.contains("\"exitCode\":110"), "out1={out1}");
        assert!(out1.contains("E_VM_OOM"), "out1={out1}");

        // 2) Value::Closure 캡처 환경 지수 복제 차단 (E_VM_OOM)
        let exp_closure = r#"
pub fn main() -> i64 effects { pure } {
  let mut f = || 0;
  let mut i = 0;
  while i < 25 {
    let g = f;
    f = || {
      let _x = g;
      return f();
    };
    i = i + 1;
  }
  return 0;
}
"#;
        let out2 = execute_source(exp_closure, 0, 3, 200_000);
        assert!(out2.contains("\"exitCode\":110"), "out2={out2}");
        assert!(out2.contains("E_VM_OOM"), "out2={out2}");

        // 3) cslab_new 메타데이터 누적 8MB 초과 차단 (E_VM_OOM)
        let cslab_oom = r#"
pub fn main() -> i64 effects { gc } {
  let mut i = 0;
  while i < 200 {
    let _s = cslab_new(4096, 8);
    i = i + 1;
  }
  return 0;
}
"#;
        let out3 = execute_source(cslab_oom, 0, 3, 200_000);
        assert!(out3.contains("\"exitCode\":110"), "out3={out3}");
        assert!(out3.contains("E_VM_OOM"), "out3={out3}");

        // 4) cslab_new + cslab_free 정상 해제는 예산을 회수해 계속 동작해야 한다.
        let cslab_ok = r#"
pub fn main() -> i64 effects { gc } {
  let mut i = 0;
  while i < 120 {
    let s = cslab_new(4096, 8);
    cslab_free(s);
    i = i + 1;
  }
  return 0;
}
"#;
        let out4 = execute_source(cslab_ok, 0, 3, 200_000);
        assert!(out4.contains("\"ok\":true"), "out4={out4}");

        // 5) 배열 자기 중첩(`a[0] = a`) 지수/깊이 폭증 차단 (E_VM_OOM)
        let self_nest_arr = r#"
pub fn main() -> i64 effects { pure } {
  let mut a = [1, 2];
  let mut i = 0;
  while i < 200 {
    a[0] = a;
    i = i + 1;
  }
  return 0;
}
"#;
        let out5 = execute_source(self_nest_arr, 0, 3, 200_000);
        assert!(out5.contains("\"exitCode\":110"), "out5={out5}");
        assert!(out5.contains("E_VM_OOM"), "out5={out5}");
    }

    #[test]
    fn test_closure_and_if_expr_defer_and_let_own_cleanup() {
        // 클로저(return 및 trailing expr)와 if-표현식 블록 모두 defer(LIFO)와 let own 해제가 누락 없이 실행되어야 한다.
        let src = r#"
pub fn main() -> i64 effects { io, mem } {
  let c1 = |v| {
    let own p = mem_alloc(16);
    mem_set_i64(p, 0, v);
    defer { print_i64(1); }
    defer { print_i64(2); }
    return mem_get_i64(p, 0) + 1;
  };
  let r1 = c1(10);
  assert(r1 == 11);

  let c2 = |v| {
    let own p = mem_alloc(16);
    mem_set_i64(p, 0, v);
    defer { print_i64(3); }
    mem_get_i64(p, 0) * 2
  };
  let r2 = c2(21);
  assert(r2 == 42);

  let r3 = if true {
    let own p = mem_alloc(16);
    mem_set_i64(p, 0, 77);
    defer { print_i64(4); }
    defer { print_i64(5); }
    mem_get_i64(p, 0)
  } else {
    0
  };
  assert(r3 == 77);

  let r4 = if true {
    let own p = mem_alloc(16);
    defer { print_i64(6); }
    return 88;
  } else {
    0
  };
  assert(r4 == 88);
  return 0;
}
"#;
        // flags = 3 (forbid_unsafe + leak_fail): let own 누락 시 E_VM_LEAK(111)로 즉시 실패함
        let out = execute_source(src, 0, 3, 100_000);
        assert!(out.contains("\"ok\":true"), "out={out}");
        assert!(out.contains("\"stdout\":\"2\\n1\\n3\\n5\\n4\\n6\\n\""), "out={out}");
        assert!(out.contains("\"liveBlocks\":0"), "out={out}");
    }

    #[test]
    fn test_deep_cfg_pred_and_else_if_chains_rejected() {
        // 1) 깊은 #[cfg(not(not(...)))] 및 #[cfg(all(vm, all(...)))] 재귀 차단
        let depth = config::MAX_PARSE_DEPTH + 64;
        let deep_cfg = format!(
            "#[cfg({}vm{})]\npub fn main() -> i64 effects {{ pure }} {{ return 0; }}\n",
            "not(".repeat(depth),
            ")".repeat(depth)
        );
        let out_cfg = execute_source(&deep_cfg, 1, 1, 0);
        assert!(out_cfg.contains("\"ok\":false"), "out_cfg={out_cfg}");
        assert!(out_cfg.contains("E_CFG_DEPTH_EXCEEDED"), "out_cfg={out_cfg}");

        let deep_all_cfg = format!(
            "#[cfg({}vm{})]\npub fn main() -> i64 effects {{ pure }} {{ return 0; }}\n",
            "all(vm, ".repeat(depth),
            ")".repeat(depth)
        );
        let out_all_cfg = execute_source(&deep_all_cfg, 1, 1, 0);
        assert!(out_all_cfg.contains("\"ok\":false"), "out_all_cfg={out_all_cfg}");
        assert!(out_all_cfg.contains("E_CFG_DEPTH_EXCEEDED"), "out_all_cfg={out_all_cfg}");

        // 2) 깊은 문장 `else if` 체인 차단
        let mut deep_stmt_if = String::from("pub fn main() -> i64 effects { pure } {\n  if false { return 1; }");
        for _ in 0..depth {
            deep_stmt_if.push_str(" else if false { return 1; }");
        }
        deep_stmt_if.push_str(" else { return 0; }\n}\n");
        let out_stmt = execute_source(&deep_stmt_if, 1, 1, 0);
        assert!(out_stmt.contains("\"ok\":false"), "out_stmt={out_stmt}");
        assert!(out_stmt.contains("\"code\":\"E20\""), "out_stmt={out_stmt}");

        // 3) 깊은 표현식 `else if` 체인 차단
        let mut deep_expr_if = String::from("pub fn main() -> i64 effects { pure } {\n  let v = if false { 1 }");
        for _ in 0..depth {
            deep_expr_if.push_str(" else if false { 1 }");
        }
        deep_expr_if.push_str(" else { 0 };\n  return v;\n}\n");
        let out_expr = execute_source(&deep_expr_if, 1, 1, 0);
        assert!(out_expr.contains("\"ok\":false"), "out_expr={out_expr}");
        assert!(out_expr.contains("\"code\":\"E20\""), "out_expr={out_expr}");

        // 4) 정상 깊이의 #[cfg(not(not(vm)))] 및 else if 체인은 통과해야 한다.
        let ok_src = r#"
#[cfg(not(not(vm)))]
pub fn main() -> i64 effects { pure } {
  let x = if false { 1 } else if false { 2 } else if true { 3 } else { 4 };
  if x == 1 { return 10; } else if x == 2 { return 20; } else if x == 3 { return 0; } else { return 40; }
}
"#;
        let out_ok = execute_source(ok_src, 0, 3, 100_000);
        assert!(out_ok.contains("\"ok\":true"), "out_ok={out_ok}");
    }

    #[test]
    fn test_v55_provide_scope_algebra_prop_and_smt_witness() {
        let src = r#"
use std.provide;
use std.algebra;
use std.prop;

pub fn main() -> i64 effects { io, mem } {
  let fs = memfs_new();
  memfs_put(fs, "/cfg.txt", "ok");
  let mut dt = 0;
  provide env { MemFs(fs), MockClockAt(1700000000000) } {
    let t0 = svc_time_ms(env);
    provide inner from env { MockClockAt(1700000005000) } {
      dt = svc_time_ms(inner) - t0;
      assert(svc_fs_exists(inner, "/cfg.txt") == 1);
    }
  }
  memfs_free(fs);

  let mut tick_val = 0;
  scope sc {
    tick_val = rt_tick(sc);
  }
  assert(tick_val == 1);

  // DualQ16: f(x) = x^2 at x = 3.0 -> val=9.0, der=6.0 (Q16.16)
  let x = dual_var(3 * 65536);
  let y = dual_mul(x, x);
  assert(dual_val(y) == 9 * 65536);
  assert(dual_der(y) == 6 * 65536);

  // GF(2^8): a * inv(a) == 1
  let inv = gf256_inv(83);
  assert(gf256_mul(83, inv) == 1);

  // SplitMix64 deterministic prop tape
  let tape = prop_tape_new(42);
  let v = prop_i64(tape, 10, 20);
  assert(v >= 10 && v <= 20);
  prop_tape_free(tape);

  let res = timeout(5, -1) { dt + 42 };
  print_i64(res);
  return 0;
}
"#;
        let out = execute_source(src, 0, 3, 200_000);
        assert!(out.contains("\"ok\":true"), "out={out}");
        assert!(out.contains("\"stdout\":\"5042\\n\""), "out={out}");

        // Concrete SMT witness JSON on contract violation
        let bad_contract = r#"
fn need_ge_5(x: i64) -> i64
  requires { x >= 5 }
  effects { pure }
{
  return x;
}
pub fn main() -> i64 effects { pure } {
  return need_ge_5(2);
}
"#;
        let out_w = execute_source(bad_contract, 0, 3, 50_000);
        assert!(out_w.contains("\"ok\":false"), "out_w={out_w}");
        assert!(out_w.contains("\"smtWitness\":{\"kind\":\"requires\""), "out_w={out_w}");
        assert!(out_w.contains("\"counterexample\":2,\"bound\":5"), "out_w={out_w}");
        assert!(out_w.contains("\"suggestedContract\":"), "out_w={out_w}");
    }

    #[test]
    fn test_v6_prove_total_secret_ct_and_leveled_locks() {
        // 1) Valid #[never_panics] + #[total] + prove + decreasing leveled locks
        let ok_src = r#"
use std.verify;

#[total]
fn sum_down(n: i64) -> i64
  requires { n >= 0 }
  effects { pure }
{
  let mut i = n;
  let mut acc = 0;
  while i > 0 decreases { i } {
    acc = acc + i;
    i = i - 1;
  }
  prove { acc >= 0 };
  return acc;
}

pub fn main() -> i64 effects { io, mem } {
  let l1 = lock_new();
  let l2 = lock_new();
  lock_acquire_level(l1, 10);
  lock_acquire_level(l2, 5);
  let s = sum_down(10);
  lock_release_level(l2, 5);
  lock_release_level(l1, 10);
  lock_free(l2);
  lock_free(l1);
  print_i64(s);
  return 0;
}
"#;
        let out_ok = execute_source(ok_src, 0, 3, 100_000);
        assert!(out_ok.contains("\"ok\":true"), "out_ok={out_ok}");
        assert!(out_ok.contains("\"stdout\":\"55\\n\""), "out_ok={out_ok}");

        // 2) Constant-time Secret<T> branch violation -> E88
        let ct_bad = r#"
fn bad_ct(key: Secret<i64>) -> i64 effects { pure } {
  if key > 0 { return 1; }
  return 0;
}
pub fn main() -> i64 effects { pure } { return bad_ct(1); }
"#;
        let out_ct = execute_source(ct_bad, 1, 1, 0);
        assert!(out_ct.contains("\"code\":\"E88\""), "out_ct={out_ct}");

        // 3) Leveled lock order inversion -> E89
        let lk_bad = r#"
use std.verify;
pub fn main() -> i64 effects { mem } {
  let l1 = lock_new();
  let l2 = lock_new();
  lock_acquire_level(l1, 5);
  lock_acquire_level(l2, 10);
  return 0;
}
"#;
        let out_lk = execute_source(lk_bad, 1, 1, 0);
        assert!(out_lk.contains("\"code\":\"E89\""), "out_lk={out_lk}");

        // 4) #[never_panics] calling panic -> E75; #[total] using loop -> E76
        let np_bad = r#"
#[never_panics]
fn bad_np() -> i64 effects { pure } { panic("boom"); return 0; }
pub fn main() -> i64 effects { pure } { return bad_np(); }
"#;
        assert!(execute_source(np_bad, 1, 1, 0).contains("\"code\":\"E75\""));

        let tot_bad = r#"
#[total]
fn bad_tot() -> i64 effects { pure } { loop { break; } return 0; }
pub fn main() -> i64 effects { pure } { return bad_tot(); }
"#;
        assert!(execute_source(tot_bad, 1, 1, 0).contains("\"code\":\"E76\""));
    }

    #[test]
    fn test_v6_security_hardening_and_parity() {
        // 1) Contract expression bypass blocked (requires executing print_i64 / Secret branch)
        let bad_req = r#"
fn sneaky(k: Secret<i64>) -> i64
  requires { if k > 0 { print_i64(k); 1 } else { 1 } == 1 }
  effects { pure }
{ return 0; }
pub fn main() -> i64 effects { pure } { return sneaky(1); }
"#;
        let out_req = execute_source(bad_req, 1, 1, 0);
        assert!(out_req.contains("\"code\":\"E88\"") && out_req.contains("\"code\":\"E82\""), "out_req={out_req}");

        // 2) Indirect CallExpr [impure_fn][0]() effect bypass blocked
        let bad_indirect = r#"
fn noisy() -> i64 effects { io } { print_i64(1); return 0; }
fn pure_fn() -> i64 effects { pure } { return [noisy][0](); }
pub fn main() -> i64 effects { pure } { return pure_fn(); }
"#;
        let out_ind = execute_source(bad_indirect, 1, 1, 0);
        assert!(out_ind.contains("\"code\":\"E47\""), "out_ind={out_ind}");

        // 3) Secret tag cannot be downgraded via Trusted<i64> or base pointer offset
        let bad_down = r#"
fn leak(sec: Secret<i64>) -> i64 effects { io } {
  let x: Trusted<i64> = sec;
  print_i64(x);
  return 0;
}
pub fn main() -> i64 effects { io } { return leak(9); }
"#;
        assert!(execute_source(bad_down, 1, 1, 0).contains("\"code\":\"E82\""));

        let bad_ptr = r#"
fn leak_ptr(buf: i64, sec: Secret<i64>) -> i64 effects { mem } {
  return mem_get_i64(buf + sec * 8, 0);
}
pub fn main() -> i64 effects { mem } { let b = mem_alloc(64); return leak_ptr(b, 1); }
"#;
        assert!(execute_source(bad_ptr, 1, 1, 0).contains("\"code\":\"E88\""));

        // 4) E76 unbounded decreases & E75 unproven variable divisor & E71 div0 & E77 const-false prove
        let bad_dec = r#"
#[total]
fn inf(n: i64) -> i64 effects { pure } {
  let mut v = n;
  while v < 10 decreases { v } { v = v - 1; }
  return v;
}
pub fn main() -> i64 effects { pure } { return inf(5); }
"#;
        assert!(execute_source(bad_dec, 1, 1, 0).contains("\"code\":\"E76\""));

        let bad_np_div = r#"
#[never_panics]
fn d(a: i64, b: i64) -> i64 effects { pure } { return a / b; }
pub fn main() -> i64 effects { pure } { return d(10, 2); }
"#;
        assert!(execute_source(bad_np_div, 1, 1, 0).contains("\"code\":\"E75\""));

        let bad_div0 = r#"
pub fn main() -> i64 effects { pure } { return 10 / 0; }
"#;
        assert!(execute_source(bad_div0, 1, 1, 0).contains("\"code\":\"E71\""));

        let bad_prove = r#"
pub fn main() -> i64 effects { pure } { prove { 2 + 2 == 5 }; return 0; }
"#;
        assert!(execute_source(bad_prove, 1, 1, 0).contains("\"code\":\"E77\""));

        // 5) Nested E89 inside expression & IfExpr
        let bad_lk_expr = r#"
use std.verify;
pub fn main() -> i64 effects { mem } {
  let l1 = lock_new();
  let l2 = lock_new();
  let _ = lock_acquire_level(l1, 5) + lock_acquire_level(l2, 10);
  return 0;
}
"#;
        assert!(execute_source(bad_lk_expr, 1, 1, 0).contains("\"code\":\"E89\""));

        // 6) Deep left-assoc chain & nested provide/scope depth limits prevent stack overflow
        let chain = format!("pub fn main() -> i64 effects {{ pure }} {{ return {}; }}", vec!["1"; 200].join(" + "));
        assert!(execute_source(&chain, 1, 1, 0).contains("\"code\":\"E20\""));

        // 7) memfs_put HEAP_BUDGET enforcement (8 MB cap)
        let mut big = String::from("use std.provide; pub fn main() -> i64 effects { mem } { let fs = memfs_new(); let s = \"");
        for _ in 0..32000 { big.push('A'); }
        big.push_str("\"; let mut i = 0; while i < 400 { memfs_put(fs, \"k\", s); i = i + 1; } memfs_free(fs); return 0; }");
        let out_ok_overwrite = execute_source(&big, 0, 3, 200_000);
        assert!(out_ok_overwrite.contains("\"ok\":true"), "overwrite should recycle mem: {out_ok_overwrite}");

        // 8) Parity: std.algebra lo/hi packing, trop_*, padic_*, dual_deriv, 64-bit hex, nested >>, impl methods
        let parity = r#"
use std.algebra;

struct Counter { v: i64 }
impl Counter {
  pub fn add(self: Counter, dx: i64) -> i64 effects { pure } {
    return self.v + dx;
  }
}

fn accept_nested(x: Secret<Option<i64>>) -> i64 effects { pure } { return 0; }

pub fn main() -> i64 effects { io, pure } {
  let r = proj_new(3, 4);
  assert(proj_num(r) == 3 && proj_den(r) == 4);
  assert((r & 0xFFFFFFFF) == 3);
  assert(((r >> 32) & 0xFFFFFFFF) == 4);
  assert(trop_add(trop_mul(3, 4), 10) == 7);
  assert(padic_val_2(24) == 3);
  assert(padic_val_p(54, 3) == 3);
  assert(padic_ultrametric_holds(12, 20, 28) == 1);
  let d = dual_new(3 * 65536, 65536);
  let d2 = dual_mul(d, d);
  assert(dual_val(d2) == 9 * 65536 && dual_deriv(d2) == 6 * 65536);
  let hi_hex = 0xFFFFFFFFFFFFFFFF;
  assert(hi_hex == -1);
  let c = Counter { v: 40 };
  print_i64(c.add(2));
  return 0;
}
"#;
        let out_p = execute_source(parity, 0, 3, 100_000);
        assert!(out_p.contains("\"ok\":true"), "parity failed: {out_p}");
        assert!(out_p.contains("\"stdout\":\"42\\n\""), "parity stdout: {out_p}");
    }

    #[test]
    fn test_v64_for_ctfe_freeze_ro_ref_and_algebraic_effects() {
        let src = r#"
effect Yield { fn emit(v: i64) -> i64; }
effect State { fn get() -> i64; fn put(v: i64) -> i64; }

const fn sq_lut_fn(i: i64) -> i64 effects { pure } {
  return (i + 1) * (i + 1);
}

const SQ_LUT: [i64; 8] = const_table(8, sq_lut_fn);

fn bump_ref(p: &mut i64, d: i64) -> i64 effects { mem } {
  *p = *p + d;
  return *p;
}

eff fn range_gen(n: i64) -> i64 effects { Yield } {
  let mut sum = 0;
  for i in 0..n {
    let ack = perform Yield::emit(i);
    sum = sum + ack;
  }
  return sum;
}

eff fn nested_gen(n: i64) -> i64 effects { Yield } {
  let a = range_gen(n);
  let b = perform Yield::emit(100);
  return a + b;
}

eff fn state_acc(n: i64) -> i64 effects { State } {
  for i in 1..=n {
    let cur = perform State::get();
    perform State::put(cur + i);
  }
  return perform State::get();
}

pub fn main() -> i64 effects { io, mem } {
  // 1) for .. & ..= + const_table
  let mut s = 0;
  for i in 0..4 {
    s = s + SQ_LUT[i]; // 1 + 4 + 9 + 16 = 30
  }
  assert(s == 30);

  // 2) &mut x / *p / *p = v
  let mut x = 10;
  let after = bump_ref(&mut x, 32);
  assert(after == 42 && x == 42);

  // 3) 1-shot Algebraic Effects (generator + nested + abort + state)
  let mut total = 0;
  let r1 = handle {
    nested_gen(4)
  } with {
    Yield::emit(v, k) => {
      total = total + v;
      resume(k, v * 2);
    }
  };
  // v = 0,1,2,3,100 -> total=106, r1 = (0+2+4+6) + 200 = 212
  assert(total == 106 && r1 == 212);

  let r_abort = handle {
    range_gen(10)
  } with {
    Yield::emit(v, k) => {
      if v == 2 { abort(777); }
      else { resume(k, v); }
    }
  };
  assert(r_abort == 777);

  let mut st = 100;
  let r_st = handle {
    state_acc(5)
  } with {
    State::get(k) => { resume(k, st); }
    State::put(nv, k) => { st = nv; resume(k, 0); }
  };
  assert(st == 115 && r_st == 115);

  print_i64(s + x + r1 + r_abort + r_st); // 30+42+212+777+115 = 1176
  return 0;
}
"#;
        let out = execute_source(src, 0, 3, 200_000);
        assert!(out.contains("\"ok\":true"), "v64 parity failed: {out}");
        assert!(out.contains("\"stdout\":\"1176\\n\""), "v64 stdout: {out}");

        // mem_freeze_ro 쓰기 트랩 (TRAP_RO_WRITE = 115) 검증
        let ro_bad = r#"
pub fn main() -> i64 effects { mem } {
  let p = mem_alloc(16);
  mem_set_i64(p, 0, 99);
  mem_freeze_ro(p);
  mem_set_i64(p, 0, 123);
  return 0;
}
"#;
        let out_ro = execute_source(ro_bad, 0, 3, 50_000);
        assert!(out_ro.contains("\"ok\":false"), "ro write must trap: {out_ro}");
        assert!(out_ro.contains("\"exitCode\":115") && out_ro.contains("E_VM_RO_WRITE"), "ro trap={out_ro}");
    }

    #[test]
    fn test_v64_static_e48_move_and_e79_dangling_ref_blocked() {
        let uam = r#"
pub fn main() -> i64 effects { mem } {
  let a = mem_alloc(8);
  let b = move(a);
  let c = mem_get_i64(a, 0);
  mem_free(b);
  return c;
}
"#;
        let out_uam = execute_source(uam, 0, 1, 50_000);
        assert!(out_uam.contains("\"ok\":false") && out_uam.contains("\"code\":\"E48\""), "uam={out_uam}");

        let dang = r#"
fn bad_ref() -> &i64 effects { pure } {
  let x = 7;
  let p = &x;
  return p;
}
pub fn main() -> i64 effects { pure } {
  let _ = bad_ref();
  return 0;
}
"#;
        let out_d = execute_source(dang, 0, 1, 50_000);
        assert!(out_d.contains("\"ok\":false") && out_d.contains("\"code\":\"E79\""), "dang={out_d}");
    }

    #[test]
    fn test_v91_d1_bugfixes_verify_and_vm() {
        // 1) Expr::IfExpr join_vars: Secret leaked via if-expr branch mutation must still trigger E82
        let sec_if = r#"
fn leak_via_if(k: Secret<i64>, flag: bool) -> i64 effects { io, pure } {
  let mut out = 0;
  let _ = if flag { out = k; 1 } else { 0 };
  print_i64(out);
  return 0;
}
pub fn main() -> i64 effects { pure } { return 0; }
"#;
        let r1 = execute_source(sec_if, 1, 0, 50_000);
        assert!(r1.contains("\"ok\":false") && r1.contains("\"code\":\"E82\""), "r1={r1}");

        // 2) #[never_panics] allows IEEE-754 f64 / while still blocking i64 /
        let f64_np = r#"
#[never_panics]
fn safe_ratio(a: f64, b: f64) -> f64 effects { pure } {
  return a / b;
}
pub fn main() -> i64 effects { io, pure } {
  let r = safe_ratio(1.0, 0.0);
  println(f"r={r}");
  return 0;
}
"#;
        let r2 = execute_source(f64_np, 0, 1, 50_000);
        assert!(r2.contains("\"ok\":true") && r2.contains("r=Inf"), "r2={r2}");

        // 3) #[total] v / 2 requires strictly positive condition (v >= 0 must be rejected, v > 0 accepted)
        let bad_div2 = r#"
#[total]
fn bad_half(mut x: i64) -> i64 effects { pure } {
  while x >= 0 decreases { x } { x = x / 2; }
  return x;
}
pub fn main() -> i64 effects { pure } { return 0; }
"#;
        let r3a = execute_source(bad_div2, 1, 0, 50_000);
        assert!(r3a.contains("\"ok\":false") && r3a.contains("\"code\":\"E76\""), "r3a={r3a}");

        let ok_div2 = r#"
#[total]
fn ok_half(mut x: i64) -> i64 effects { pure } {
  let mut steps = 0;
  while x > 0 decreases { x } { x = x / 2; steps = steps + 1; }
  return steps;
}
pub fn main() -> i64 effects { pure } { return ok_half(16); }
"#;
        let r3b = execute_source(ok_div2, 0, 1, 50_000);
        assert!(r3b.contains("\"ok\":true") && r3b.contains("\"returnValue\":5"), "r3b={r3b}");

        // 4) eval_block_as_expr preserves outer mutations + ref_cells Field/Index + fmt_f64_compact NaN/Inf/large
        let vm_fixes = r#"
struct Box2 { v: i64 }
pub fn main() -> i64 effects { io, mem } {
  let mut x = 5;
  let r = if true { x = x + 10; 42 } else { 0 };
  assert(x == 15 && r == 42);
  let mut b = Box2 { v: 1 };
  let pb = &mut b;
  *pb = Box2 { v: 77 };
  assert(b.v == 77);
  let mut arr = [1, 2, 3];
  let pa = &mut arr;
  *pa = [10, 20, 30];
  assert(arr[1] == 20);
  let nan_v = 0.0 / 0.0;
  let inf_v = -1.0 / 0.0;
  let big_v = 1.5e20;
  println(f"{nan_v},{inf_v},{big_v}");
  return 0;
}
"#;
        let r4 = execute_source(vm_fixes, 0, 3, 50_000);
        assert!(r4.contains("\"ok\":true") && r4.contains("NaN,-Inf,1.5e+20"), "r4={r4}");
    }

    #[test]
    fn test_v91_d1_tuples_pattern2_ops_display_strings_fnmut_iter_f128() {
        let src = r#"
use std.f128;

trait Scorable {
  fn base(self: Self) -> i64;
  fn doubled(self: Self) -> i64 effects { pure } {
    return self.base() * 2;
  }
}

#[value]
struct Vec2 {
  x: i64,
  y: i64,
}

impl Scorable for Vec2 {
  fn base(self: Vec2) -> i64 effects { pure } { return self.x + self.y; }
}

impl Add for Vec2 {
  fn add(self: Vec2, rhs: Vec2) -> Vec2 effects { pure } {
    return Vec2 { x: self.x + rhs.x, y: self.y + rhs.y };
  }
}

impl Neg for Vec2 {
  fn neg(self: Vec2) -> Vec2 effects { pure } {
    return Vec2 { x: -self.x, y: -self.y };
  }
}

impl Eq for Vec2 {
  fn eq(self: Vec2, rhs: Vec2) -> bool effects { pure } {
    return self.x == rhs.x && self.y == rhs.y;
  }
}

impl Display for Vec2 {
  fn fmt(self: Vec2) -> str effects { pure } {
    return f"({self.x},{self.y})";
  }
}

enum Opt { Some(i64), None }

struct Counter { cur: i64, end: i64 }

impl Counter {
  fn next(&mut self) -> Opt effects { pure } {
    if self.cur >= self.end { return Opt::None; }
    let v = self.cur;
    self.cur = self.cur + 1;
    return Opt::Some(v);
  }
}

pub fn main() -> i64 effects { io, mem } {
  // 1) 1st-class Tuples
  let mut t = (10, 20);
  assert(t.0 == 10 && t.1 == 20);
  t.0 = 15;
  let (ta, tb) = t;
  assert(ta == 15 && tb == 20);

  // 2) Pattern 2.0 (let x = match, |, ..=, if guard, string/bool/tuple patterns)
  let cls = match 7 {
    1 | 2 => "low",
    3..=10 => "mid",
    n if n > 10 => "high",
    _ => "other",
  };
  assert(cls == "mid");
  let tcls = match (true, "go") {
    (true, "go") => 100,
    _ => 0,
  };
  assert(tcls == 100);

  // 3) Operator overloading + Display + default trait method
  let v1 = Vec2 { x: 3, y: 4 };
  let v2 = Vec2 { x: 5, y: 6 };
  let v3 = v1 + v2;
  assert(v3 == Vec2 { x: 8, y: 10 });
  assert((-v1) == Vec2 { x: -3, y: -4 });
  assert(v1.doubled() == 14);
  assert(f"{v3}" == "(8,10)");

  // 4) 1st-class String / str
  let s = String::from("Synapse") + " Lang";
  assert(s.len() == 12 && s.contains("Lang") && s[0..7] == "Synapse");
  assert(s[0..3].to_upper() == "SYN");

  // 5) FnMut shared-cell mutable captures
  let mut total = 0;
  let mut add_to = |d: i64| { total = total + d; total };
  assert(add_to(5) == 5);
  assert(add_to(7) == 12);
  assert(total == 12);

  // 6) Iterator `for x in coll` (array + custom &mut self Iterator)
  let mut arr_sum = 0;
  for v in [2, 4, 6, 8] { arr_sum = arr_sum + v; }
  assert(arr_sum == 20);
  let mut it = Counter { cur: 1, end: 5 };
  let mut it_sum = 0;
  for n in it { it_sum = it_sum + n; }
  assert(it_sum == 10);

  // 7) 106-bit F128 quad-precision & f64_fma
  let one_e16 = 10000000000000000.0_f128;
  let back = (one_e16 + 1.0_f128) - one_e16;
  assert((back - 1.0_f128).abs().to_f64() < 1e-30);
  let pi = 3.1415926535897932384626433832795_f128;
  assert((pi - F128::pi()).abs().to_f64() < 1e-30);
  let s2 = F128::from_i64(2).sqrt();
  assert((s2 * s2 - F128::from_i64(2)).abs().to_f64() < 1e-29);
  assert(f64_fma(2.0, 3.0, 4.0) == 10.0);
  println(f"pi={pi}");
  return 0;
}
"#;
        let out = execute_source(src, 0, 3, 500_000);
        assert!(out.contains("\"ok\":true"), "out={out}");
        assert!(out.contains("pi=3.141592653589793238462643383279"), "out={out}");
    }
}
