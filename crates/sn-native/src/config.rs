//! `sn-native` 중앙 설정 상수 (하드코딩 방지)

/// PE DOS 스텁 영역 크기
pub const PE_DOS_STUB_SIZE: usize = 0x80;

/// PE 메모리 섹션 정렬 단위
pub const PE_SECTION_ALIGNMENT: u32 = 0x1000;

/// PE 파일 섹션 정렬 단위
pub const PE_FILE_ALIGNMENT: u32 = 0x200;

/// PE 헤더 전체 파일 크기
pub const PE_HEADERS_SIZE: u32 = 0x200;

/// `.text` 섹션 시작 RVA
pub const PE_TEXT_RVA: u32 = 0x1000;

/// PE32+ 실행 파일(`.exe`) 기본 이미지 베이스
pub const PE_EXE_IMAGE_BASE: u64 = 0x0000_0001_4000_0000;

/// PE32+ 동적 라이브러리(`.dll`) 기본 이미지 베이스
pub const PE_DLL_IMAGE_BASE: u64 = 0x0000_0001_8000_0000;

/// PE 매직·플래그 상수
pub const PE_MACHINE_AMD64: u16 = 0x8664;
pub const PE_OPT_MAGIC_PE32_PLUS: u16 = 0x020B;
pub const PE_CHAR_EXE: u16 = 0x0022; // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE
pub const PE_CHAR_DLL: u16 = 0x2022; // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE | DLL
pub const PE_SUBSYSTEM_CONSOLE: u16 = 3;
pub const PE_DLL_CHAR_HIGH_ENTROPY_VA: u16 = 0x0020;
pub const PE_DLL_CHAR_DYNAMIC_BASE: u16 = 0x0040;
pub const PE_DLL_CHAR_NX_COMPAT: u16 = 0x0100;
pub const PE_DLL_CHAR_HARDENED: u16 =
    PE_DLL_CHAR_HIGH_ENTROPY_VA | PE_DLL_CHAR_DYNAMIC_BASE | PE_DLL_CHAR_NX_COMPAT;
pub const PE_SCN_CODE_RX: u32 = 0x6000_0020; // CNT_CODE | MEM_EXECUTE | MEM_READ
pub const PE_SCN_IDATA_RW: u32 = 0xC000_0040; // CNT_INITIALIZED_DATA | MEM_READ | MEM_WRITE
pub const PE_SCN_EDATA_R: u32 = 0x4000_0040; // CNT_INITIALIZED_DATA | MEM_READ
pub const PE_SCN_RELOC_R: u32 = 0x4200_0040; // CNT_INITIALIZED_DATA | MEM_DISCARDABLE | MEM_READ
pub const PE_DEFAULT_STACK_RESERVE: u64 = 0x0010_0000;
pub const PE_DEFAULT_STACK_COMMIT: u64 = 0x0001_0000;
pub const PE_DEFAULT_HEAP_RESERVE: u64 = 0x0010_0000;
pub const PE_DEFAULT_HEAP_COMMIT: u64 = 0x0001_0000;

/// Linux ELF64 정적 PIE (`ET_DYN`, ASLR 지원) 상수
pub const ELF64_VADDR_BASE: u64 = 0;
pub const ELF64_TYPE_DYN: u16 = 3;
pub const ELF64_HEADER_SIZE: usize = 64;
pub const ELF64_PHDR_SIZE: usize = 56;
pub const ELF64_MACHINE_X86_64: u16 = 62;
pub const ELF64_PT_LOAD: u32 = 1;
pub const ELF64_PF_RX: u32 = 5; // PF_R | PF_X
pub const ELF64_PAGE_ALIGN: u64 = 0x1000;

/// ABI 스택 규약 상수
pub const WIN64_SHADOW_SPACE: i32 = 32;
pub const STACK_ALIGNMENT: i32 = 16;

/// OS 표준 출력 / 시스템 콜 상수
pub const WIN32_STD_OUTPUT_HANDLE: i32 = -11;
pub const WIN32_HEAP_ZERO_MEMORY: i32 = 8;
pub const WIN32_GENERIC_READ: i64 = 0x8000_0000;
pub const WIN32_GENERIC_WRITE: i64 = 0x4000_0000;
pub const WIN32_FILE_SHARE_READ: i32 = 1;
pub const WIN32_CREATE_ALWAYS: i32 = 2;
pub const WIN32_OPEN_EXISTING: i32 = 3;
pub const WIN32_FILE_ATTR_NORMAL: i32 = 0x80;
pub const WIN32_MOVEFILE_REPLACE_EXISTING: i32 = 1;
pub const WIN32_INFINITE: i32 = -1;
pub const WIN32_STARTUPINFOA_SIZE: i32 = 104;
pub const LINUX_SYS_WRITE: i64 = 1;
pub const LINUX_SYS_EXIT: i64 = 60;

/// Win32 기본 임포트 DLL 및 심볼 목록 (인덱스 0..17 고정)
pub const KERNEL32_DLL_NAME: &str = "KERNEL32.dll";
pub const KERNEL32_IMPORTS: &[&str] = &[
    "ExitProcess",
    "GetStdHandle",
    "WriteFile",
    "GetProcessHeap",
    "HeapAlloc",
    "CreateFileA",
    "ReadFile",
    "CloseHandle",
    "GetCommandLineA",
    "CreateDirectoryA",
    "DeleteFileA",
    "MoveFileExA",
    "CreateProcessA",
    "WaitForSingleObject",
    "GetExitCodeProcess",
    "GetTickCount64",
    "LoadLibraryA",
    "GetProcAddress",
    "HeapFree",
];

/// 내장 64비트 정수 출력 루틴 심볼명
pub const RUNTIME_PRINT_I64_SYM: &str = "__sn_print_i64";
