//! `sn-typeck` 중앙 설정 상수

/// Opaque 증분 캐시 폴더명
pub const CACHE_DIR_NAME: &str = ".sn-cache";

/// Opaque 이중 해시 캐시 파일명
pub const CACHE_FILE_NAME: &str = "opaque_cache.tsv";

/// 민감 출력 싱크 함수 접두사 (`Secret<T>` 노출 차단)
pub const SECRET_OUTPUT_SINKS: &[&str] = &[
    "log",
    "print",
    "println",
    "print_i64",
    "print_i32",
    "eprint",
    "format",
    "emit_log",
];

/// 위험 부수효과 싱크 함수 접두사 (`Tainted<T>` 유입 차단)
pub const TAINTED_SENSITIVE_SINKS: &[&str] = &[
    "shell",
    "exec",
    "run_shell",
    "raw_sql",
    "sql_exec",
    "fs_write",
    "write_file",
    "native_ffi",
];

/// v1 `wire`에서 민감 싱크로 분류되는 `to` 토픽 접두사
pub const WIRE_SENSITIVE_PREFIXES: &[&str] = &["shell:", "fs_write:", "raw_sql:", "ffi:", "native_ffi:"];
