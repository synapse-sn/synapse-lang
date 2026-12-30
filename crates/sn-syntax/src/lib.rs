//! Synapse Lang (`.sn` v2.0) 구문 분석 크레이트 (`sn-syntax`, 외부 크레이트 0개)

pub mod ast;
pub mod config;
pub mod lexer;
pub mod parser;
pub mod token;

pub use ast::*;
pub use lexer::{tokenize, ParseError};
pub use parser::parse_source;
pub use token::{Span, Token, TokenKind};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_v1_control_script_compat() {
        let src = r#"
policy strict_edge {
  taint untrusted -> deny shell, fs_write, native_ffi;
  allow bus_emit, vault_read;
  quota timeout_ms = 200;
}
native fn fast_score(a: i32, b: i32) -> i32 via wasm {
  return (a * 2) + b;
}
native fn rust_blake3(ptr: i64, len: i32) -> i64 via ffi "synapse_native_core";
invariant clip_valid {
  cause "점수 범위 초과";
  require payload.score >= 0 && payload.score <= 100;
  effect "dead_letter";
  severity critical;
}
wire aside_to_bot {
  from "aside.clip.captured" as untrusted;
  guard strict_edge;
  sanitize clip_sanitizer;
  check clip_valid;
  to "bot.discord.publish";
  on_error "runner.dead_letter";
}
"#;
        let prog = parse_source(src).expect("v1 호환 파싱 성공");
        assert_eq!(prog.policies.len(), 1);
        assert_eq!(prog.functions.len(), 2);
        assert_eq!(prog.invariants.len(), 1);
        assert_eq!(prog.wires.len(), 1);
    }

    #[test]
    fn parse_v2_struct_contract_and_effects() {
        let src = r#"
use score.core;
pub struct ClipScore {
  guild_id: u64,
  value: i32,
  invariant { value >= 0 && value <= 100 }
}
pub fn normalize_score(raw: Tainted<i32>, guild: u64) -> Result<ClipScore, Str>
  requires { guild > 0 }
  ensures { ok(s) => s.guild_id == guild && s.value >= 0 && s.value <= 100 }
  effects { pure }
{
  let clean = sanitize_i32(raw, 0, 100)?;
  Ok(ClipScore { guild_id: guild, value: clean })
}
"#;
        let prog = parse_source(src).expect("v2 계약 문법 파싱 성공");
        assert_eq!(prog.uses, vec!["score.core"]);
        assert_eq!(prog.structs.len(), 1);
        assert_eq!(prog.functions.len(), 1);
        assert_eq!(prog.functions[0].effects, Some(vec!["pure".to_string()]));
        assert_eq!(prog.functions[0].ensures[0].ok_binder.as_deref(), Some("s"));
    }

    #[test]
    fn parse_error_reports_korean_and_span() {
        let err = parse_source("fn bad( { return 1; }").unwrap_err();
        assert!(err.message.contains("토큰") || err.message.contains("식별자"));
        assert_eq!(err.span.line, 1);
    }

    #[test]
    fn parse_hex_char_literals_and_else_if() {
        let src = r#"
pub fn classify(c: i64) -> i64 effects { pure } {
  if c == '\n' {
    return 0x10;
  } else if c == 'A' {
    return 0xC0000040;
  } else {
    return 0x0;
  }
}
"#;
        let prog = parse_source(src).expect("16진수/문자/else-if 파싱 성공");
        assert_eq!(prog.functions.len(), 1);
        assert_eq!(prog.functions[0].name, "classify");
    }

    #[test]
    fn parse_v7_total_prove_decreases_for_unsafe_lifetimes_and_floats() {
        let src = r#"
const LIMIT: i64 = 100;
type Score = i64;
enum Mode { Fast, Exact(i64) }
trait Metric { fn eval(x: i64) -> i64 effects { pure }; }

#[total]
pub fn sum_to<'a>(n: i64, r: &'a i64) -> i64
  requires { n >= 0 }
  ensures { result >= 0 }
  effects { pure }
{
  let mut acc: i64 = 0;
  let pi = 3.14;
  let mut i: i64 = 0;
  while i < n decreases { n - i } {
    prove { i >= 0 };
    acc = acc + i;
    i = i + 1;
  }
  for k in 0..=3 {
    acc = acc + k;
  }
  unsafe {
    acc = acc + *r;
  }
  return acc;
}
"#;
        let prog = parse_source(src).expect("v7.0 문법 파싱 성공");
        assert_eq!(prog.functions.len(), 1);
        assert!(prog.functions[0].is_total);
        assert_eq!(prog.functions[0].params.len(), 2);
        assert!(matches!(prog.functions[0].params[1].ty, TypeExpr::Ref { mutable: false, .. }));
    }
}
