//! `sn-mir` 중앙 설정 상수

/// SN-MIR 텍스트 포맷 버전
pub const MIR_FORMAT_VERSION: u32 = 1;

/// SN-MIR 매직 헤더
pub const MIR_MAGIC_HEADER: &str = "SNMIR";

/// 직렬화 해시 레코드 태그
pub const MIR_HASH_TAG: &str = "HASH";

/// 역직렬화 시 허용할 최대 표현식 중첩 깊이
pub const MAX_MIR_EXPR_DEPTH: usize = 128;

/// 역직렬화 시 허용할 최대 라인 수 (DoS 방어)
pub const MAX_MIR_LINES: usize = 200_000;
