//! Synapse Lang (`.sn` v2.0) 타입·Taint·Effect 검사, Opaque 증분 캐시 및 MIR Lowering (`sn-typeck`, 0-Dep)

pub mod checker;
pub mod config;
pub mod opaque_cache;

pub use checker::{check_and_lower, TypeError};
pub use opaque_cache::{
    compute_fn_body_sha256, compute_fn_interface_sha256, compute_program_interface_sha256,
    normalize_rel_key, plan_incremental_check, IncrementalPlan, ModuleInput, OpaqueCacheEntry,
    OpaqueIncrementalCache,
};

#[cfg(test)]
mod tests {
    use super::*;
    use sn_syntax::parse_source;

    #[test]
    fn blocks_tainted_secret_and_pure_effect_violations() {
        let src = r#"
pub fn leak_taint(x: Tainted<i32>) -> i32 effects { pure } {
  shell_exec(x);
  return 0;
}
pub fn leak_secret(tok: Secret<Str>) -> i32 effects { pure } {
  log(tok);
  return 0;
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("bad", src, &prog).unwrap_err();
        let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
        assert!(codes.contains(&"SN-TAINT-001"), "SN-TAINT-001 누락: {codes:?}");
        assert!(codes.contains(&"SN-EFF-001"), "SN-EFF-001 누락: {codes:?}");
        assert!(codes.contains(&"SN-SECRET-001"), "SN-SECRET-001 누락: {codes:?}");
    }

    #[test]
    fn opaque_double_hash_prevents_caller_invalidation_on_body_only_edit() {
        let base_v1 = r#"
pub fn calc(x: i32) -> i32
  requires { x >= 0 }
  ensures { result >= 0 }
  effects { pure }
{
  return x + 1;
}
"#;
        let base_body_changed = r#"
pub fn calc(x: i32) -> i32
  requires { x >= 0 }
  ensures { result >= 0 }
  effects { pure }
{
  let tmp = x * 2;
  return tmp + 5;
}
"#;
        let base_iface_changed = r#"
pub fn calc(x: i32) -> i32
  requires { x >= 10 }
  ensures { result >= 10 }
  effects { pure }
{
  return x;
}
"#;
        let caller = r#"
use base;
pub fn run(y: i32) -> i32 effects { pure } {
  return calc(y);
}
"#;

        let m_base_v1 = ModuleInput {
            name: "base".to_string(),
            source: base_v1.to_string(),
            program: parse_source(base_v1).unwrap(),
        };
        let m_caller = ModuleInput {
            name: "caller".to_string(),
            source: caller.to_string(),
            program: parse_source(caller).unwrap(),
        };

        let mut cache = OpaqueIncrementalCache::default();
        cache.update_from(&m_base_v1, true);
        cache.update_from(&m_caller, true);

        // 1) 본문만 변경 -> interface_sha256 동일 -> caller 캐시 100% 보존!
        let m_base_v2 = ModuleInput {
            name: "base".to_string(),
            source: base_body_changed.to_string(),
            program: parse_source(base_body_changed).unwrap(),
        };
        assert_eq!(
            compute_program_interface_sha256(&m_base_v1.program),
            compute_program_interface_sha256(&m_base_v2.program)
        );
        let plan_body = plan_incremental_check(&[m_base_v2, m_caller.clone()], &cache);
        assert!(plan_body.opaque_contained.contains("base"));
        assert!(plan_body.recheck.contains("base"));
        assert!(plan_body.cached_hits.contains("caller"), "본문 변경만 있을 때 상위 caller는 재검사되지 않아야 함");

        // 2) 계약(requires) 변경 -> interface_sha256 변경 -> caller까지 전파 재검사!
        let m_base_v3 = ModuleInput {
            name: "base".to_string(),
            source: base_iface_changed.to_string(),
            program: parse_source(base_iface_changed).unwrap(),
        };
        let plan_iface = plan_incremental_check(&[m_base_v3, m_caller], &cache);
        assert!(plan_iface.recheck.contains("base"));
        assert!(plan_iface.recheck.contains("caller"), "인터페이스/계약 변경 시 상위 caller 재검사 필수");
    }

    #[test]
    fn wire_taint_violation_blocked_in_v1_syntax() {
        let src = r#"
policy edge_guard {
  taint untrusted -> deny shell, native_ffi;
}
wire bad_wire {
  from "web.webhook.raw" as untrusted;
  guard edge_guard;
  to "shell:exec";
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("w", src, &prog).unwrap_err();
        assert!(errs.iter().any(|e| e.code == "TAINT_VIOLATION"));
    }

    #[test]
    fn blocks_io_builtin_in_pure_function() {
        let src = r#"
pub fn pure_print(v: i32) -> i32 effects { pure } {
  print_i64(v);
  return 0;
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("io_bad", src, &prog).unwrap_err();
        assert!(
            errs.iter().any(|e| e.code == "SN-EFF-001"),
            "SN-EFF-001 누락: {errs:?}"
        );
    }

    #[test]
    fn blocks_secret_passed_to_print_i64() {
        let src = r#"
pub fn leak_secret_num(pin: Secret<i32>) -> i32 effects { io } {
  print_i64(pin);
  return 0;
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("sec_bad", src, &prog).unwrap_err();
        assert!(
            errs.iter().any(|e| e.code == "SN-SECRET-001"),
            "SN-SECRET-001 누락: {errs:?}"
        );
    }

    #[test]
    fn blocks_arity_mismatch_and_immutable_assign() {
        let src = r#"
fn pair(a: i32, b: i32) -> i32 effects { pure } {
  return a + b;
}
pub fn bad_calls(x: i32) -> i32 effects { pure } {
  let y = 10;
  y = 20;
  return pair(x);
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("arity_mut", src, &prog).unwrap_err();
        let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
        assert!(codes.contains(&"SN-MUT-001"), "SN-MUT-001 누락: {codes:?}");
        assert!(codes.contains(&"SN-ARITY-001"), "SN-ARITY-001 누락: {codes:?}");
    }

    #[test]
    fn blocks_raw_mem_in_pure_function() {
        let src = r#"
pub fn bad_pure_mem() -> i64 effects { pure } {
  let p = mem_alloc(16);
  return mem_get_i64(p, 0);
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("bad_mem", src, &prog).unwrap_err();
        let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
        assert!(codes.contains(&"SN-EFF-001"), "pure 함수의 원시 메모리 접근이 차단되어야 함: {codes:?}");
    }

    #[test]
    fn blocks_secret_taint_bypass_vectors() {
        let src = r#"
struct Cfg {
  key: i32,
}
pub fn sanitize_fake(x: i32) -> i32 effects { pure } {
  return x;
}
pub fn bypass_arith(s: Secret<i32>) -> i32 effects { io } {
  let leaked = s + 0;
  print_i64(leaked);
  return 0;
}
pub fn bypass_cmp(s: Secret<i32>) -> bool effects { pure } {
  return s == 42;
}
pub fn bypass_field(c: Secret<Cfg>, t: Tainted<Cfg>) -> i32 effects { io } {
  print_i64(c.key);
  return t.key;
}
pub fn bypass_fake_sanitizer(raw: Tainted<i32>) -> i32 effects { pure } {
  return sanitize_fake(raw);
}
"#;
        let prog = parse_source(src).unwrap();
        let errs = check_and_lower("sec_bypass", src, &prog).unwrap_err();
        let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
        let sec_cnt = codes.iter().filter(|&&c| c == "SN-SECRET-001").count();
        let taint_cnt = codes.iter().filter(|&&c| c == "SN-TAINT-001").count();
        assert!(sec_cnt >= 3, "Secret 우회(산술·비교·필드) 차단 부족: {errs:?}");
        assert!(taint_cnt >= 2, "Tainted 우회(필드·가짜 sanitize_*) 차단 부족: {errs:?}");
    }

    #[test]
    fn blocks_secret_branch_and_records_unsafe_assumption() {
        let src_branch = r#"
pub fn timing_leak(s: Secret<i64>) -> i64 effects { pure } {
  if s == 42 {
    return 1;
  }
  while s > 0 {
    break;
  }
  return 0;
}
"#;
        let prog = parse_source(src_branch).unwrap();
        let errs = check_and_lower("sec_br", src_branch, &prog).unwrap_err();
        let br_cnt = errs.iter().filter(|e| e.code == "SN-SECRET-002").count();
        assert_eq!(br_cnt, 2, "if/while 비밀 조건 분기 모두 SN-SECRET-002 차단 필수: {errs:?}");

        let src_uns = r#"
pub fn with_unsafe(x: i64) -> i64 effects { pure } {
  unsafe {
    return x + 1;
  }
}
"#;
        let prog2 = parse_source(src_uns).unwrap();
        let mir = check_and_lower("uns_mod", src_uns, &prog2).unwrap();
        assert!(mir.assumptions.iter().any(|a| a.kind == sn_mir::AssumptionKind::UnsafeBlock));
    }
}
