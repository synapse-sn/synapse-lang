//! `sn-syntax` 중앙 설정 상수

/// 파서 최대 재귀 깊이 (스택 오버플로 방어)
pub const MAX_PARSE_DEPTH: usize = 128;

/// Synapse Lang v7.0 예약 키워드 목록
pub const KEYWORDS: &[&str] = &[
    "use", "pub", "struct", "fn", "native", "via", "wasm", "ffi", "bus", "policy", "taint",
    "allow", "deny", "quota", "invariant", "cause", "require", "effect", "severity", "wire",
    "from", "as", "guard", "sanitize", "map", "check", "to", "on_error", "requires", "ensures",
    "effects", "pure", "let", "mut", "if", "else", "while", "return", "true", "false", "ok",
    "Ok", "Err", "untrusted", "trusted", "sanitized", "critical", "warn",
    // v7.0 확장 키워드
    "const", "type", "enum", "match", "trait", "impl", "for", "in", "own", "owned", "island",
    "prove", "decreases", "unsafe", "break", "continue", "extern", "eff", "perform", "handle",
    "with", "resume", "abort", "where", "dyn", "defer",
];
