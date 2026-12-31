//! 플레이그라운드 WASM 샌드박스 상수 및 진단/트랩 코드 설정

pub const DEFAULT_MAX_STEPS: u64 = 500_000;
pub const MAX_ALLOWED_STEPS: u64 = 2_000_000;
pub const DEFAULT_MAX_MEM_BYTES: usize = 8 * 1024 * 1024;
pub const HEAP_BUDGET: usize = DEFAULT_MAX_MEM_BYTES;
pub const MAX_CALL_DEPTH: usize = 256;
pub const MAX_PARSE_DEPTH: usize = 96;
pub const MAX_VALUE_DEPTH: usize = 128;
pub const MAX_VERIFY_CLOSURE_RECHECK_DEPTH: usize = 4;
pub const MAX_SOURCE_BYTES: usize = 128 * 1024;
pub const MAX_STDOUT_BYTES: usize = 64 * 1024;
pub const MAX_ALLOC_SLOTS: usize = 32_768;

// VM 값·메타데이터 메모리 예산 추정 상수 (32/64비트 공통 결정론적 회계)
pub const VALUE_SLOT_BYTES: usize = 64;
pub const MAP_ENTRY_BYTES: usize = 48;
pub const CSLAB_BASE_BYTES: usize = 64;
pub const CSLAB_SLOT_META_BYTES: usize = 24;
pub const ISLAND_META_BYTES: usize = 64;
pub const DEFER_ENTRY_BYTES: usize = 64;
pub const OWNED_ENTRY_BYTES: usize = 32;
pub const MIN_HEAP_BLOCK_BYTES: usize = 8;
pub const MAX_CSLAB_CAP: i64 = 4096;
pub const MIN_CSLAB_OBJ_SIZE: i64 = 8;
pub const MAX_CSLAB_OBJ_SIZE: i64 = 4096;

// 가상 힙 주소 베이스 (각 슬롯당 1 MiB 간격 — OOB/UAF 정밀 탐지 + ptr+offset 연산 호환)
pub const HEAP_BASE_ADDR: i64 = 0x1000_0000;
pub const HEAP_SLOT_STRIDE: i64 = 0x0010_0000; // 1 MiB

// 컴파일러 진단 코드 (snc 공식 규격 일치)
pub const ERR_LEX: &str = "E10";
pub const ERR_PARSE: &str = "E20";
pub const ERR_MUT: &str = "E45";
pub const ERR_EFFECT: &str = "E47";
pub const ERR_MOVED: &str = "E48";
pub const ERR_DIV0: &str = "E71";
pub const ERR_CONTRACT_ENS: &str = "E72";
pub const ERR_CONTRACT_REQ: &str = "E73";
pub const ERR_NEVER_PANICS: &str = "E75";
pub const ERR_TOTAL: &str = "E76";
pub const ERR_PROVE: &str = "E77";
pub const ERR_DANGLING_REF: &str = "E79";
pub const ERR_TAINT: &str = "E81";
pub const ERR_SECRET: &str = "E82";
pub const ERR_MATCH_EXHAUSTIVE: &str = "E83";
pub const ERR_UNSAFE_FORBIDDEN: &str = "E86";
pub const ERR_CONSTANT_TIME: &str = "E88";
pub const ERR_DEADLOCK: &str = "E89";
pub const ERR_FROZEN_MUTATE: &str = "E91";
pub const ERR_GC_EFFECT_MISSING: &str = "E92";
pub const ERR_TRAIT_BOUND: &str = "E102";
pub const ERR_LIFETIME: &str = "E103";
pub const ERR_TRAIT_IMPL: &str = "E104";

// VM 샌드박스 트랩 종료 코드 (snc_vm.sn 공식 규격 일치)
pub const TRAP_STACK_OVERFLOW: i32 = 101;
pub const TRAP_DIV_ZERO: i32 = 102;
pub const TRAP_CONTRACT: i32 = 103;
pub const TRAP_MAX_STEPS: i32 = 104;
pub const TRAP_ASSERT: i32 = 113;
pub const TRAP_EFFECT_DENIED: i32 = 106;
pub const TRAP_UAF: i32 = 107;
pub const TRAP_DOUBLE_FREE: i32 = 108;
pub const TRAP_OOB: i32 = 109;
pub const TRAP_OOM: i32 = 110;
pub const TRAP_LEAK: i32 = 111;
pub const TRAP_FROZEN_WRITE: i32 = 112;
pub const TRAP_CT_VIOLATION: i32 = 114;
pub const TRAP_RO_WRITE: i32 = 115;
pub const TRAP_EFFECT_ABORT_INTERNAL: i32 = -999;

// 이펙트 비트마스크
pub const EFF_PURE: u32 = 0;
pub const EFF_IO: u32 = 1 << 0;
pub const EFF_MEM: u32 = 1 << 1;
pub const EFF_GC: u32 = 1 << 2;
pub const EFF_FFI: u32 = 1 << 3;
pub const EFF_FS: u32 = 1 << 4;
pub const EFF_NET: u32 = 1 << 5;
pub const EFF_SHELL: u32 = 1 << 6;
