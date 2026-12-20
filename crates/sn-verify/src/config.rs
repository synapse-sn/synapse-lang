//! `sn-verify` 중앙 설정 상수

/// 정수 구간 안전 최소값 (오버플로 방지)
pub const INTERVAL_MIN: i128 = -1_000_000_000_000_000_000;

/// 정수 구간 안전 최대값 (오버플로 방지)
pub const INTERVAL_MAX: i128 = 1_000_000_000_000_000_000;

/// `while` 루프 구간 추론 최대 고정점 반복 횟수
pub const MAX_LOOP_WIDEN_ITERS: usize = 8;
