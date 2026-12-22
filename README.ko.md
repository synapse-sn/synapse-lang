# ⚡ Synapse Lang (`snc`) v1.5.0

> **100% 순수 `.sn` 셀프호스팅 최적화 컴파일러(`snc_opt`) & AI · SNN · AVX2/128-bit FMA3(자동 SSE2 폴백) 자가진화 런타임 (Cargo / Rust / LLVM / MSVC 의존성 0%)**  
> 🌐 **언어 / Language**: **한국어 (Korean)** | [English (Global)](./README.md)  
> **최신 릴리즈**: [v1.5.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v1.5.0) | **언어 명세**: [SPEC.md](./SPEC.md)

`Synapse Lang`은 **제로 라이프타임 메모리 소유권 v2(필드 분리 차용 · `region` O(1) 범프 할당 · RAII Auto-Drop)**와 **효과(Effect)·계약(Contract)**을 1급 문법으로 강제하면서, 개발·테스트·AI 에이전트 단계에서는 **세대-태그 힙 가드 바이트코드 VM(`--vm`) + 시계열 자기개선(`evolve`) + 결정론적 Q16.16 SNN(`snn`)**으로 밀리초 단위 즉시 실행하고, 배포 시에는 단일 바이너리 `snc.exe` 하나로 **Windows PE32+(`.exe`/`.dll`), Linux ELF64(정적 PIE / 동적 `.so`), WebAssembly 1.0(`.wasm`), `.snb` 바이트코드**를 직접 빌드하는 시스템 프로그래밍 언어입니다.

---

## 📌 목차
1. [설치 및 빠른 시작](#-설치-및-빠른-시작)
2. [CLI 명령어 레퍼런스 (16종)](#-cli-명령어-레퍼런스)
3. [타깃별 빌드 가이드](#-타깃별-빌드-가이드)
4. [언어 문법 요약](#-언어-문법-요약)
5. [C · C++ · Rust · Linux `.so` 호환 가이드](#-c--c--rust--linux-so-호환-가이드)
6. [표준 라이브러리 (`std/`)](#-표준-라이브러리-std)
7. [디버깅 · 계약 검증 · 패키지 락파일](#-디버깅--계약-검증--패키지-락파일)
8. [3단계 셀프호스팅 부트스트랩](#-3단계-셀프호스팅-부트스트랩)

---

## 🚀 설치 및 빠른 시작

### 1. 단일 바이너리 다운로드 (권장)
[v1.5.0 릴리즈](https://github.com/synapse-sn/synapse-lang/releases/tag/v1.5.0)에서 `snc.exe` (`2,544,640 B`)를 받아 `bin/snc.exe` (또는 `PATH` 경로)에 배치하면 바로 사용할 수 있습니다. Cargo, Rust, LLVM, MSVC 설치가 필요 없습니다.

```powershell
# SHA-256 무결성 검증 (v1.5.0)
Get-FileHash .\snc.exe -Algorithm SHA256
# 기대값: 17D3350212E6CB2CA71EB2D8358F93BB210BF6C78C03EA81F71484E4652307F7
```

### 2. 첫 프로젝트 생성 & 실행
```powershell
# 새 프로젝트 초기화 (synapse.toml + src/main.sn 생성)
.\bin\snc.exe init my_app
cd my_app

# 정적 효과·계약 검증 + 실행
..\bin\snc.exe verify src\main.sn --strict
..\bin\snc.exe run src\main.sn

# 네이티브 PE32+ 실행 파일 빌드 (+ 디버그 심볼 .sndbg.json)
..\bin\snc.exe build src\main.sn --debug -o out\my_app.exe
```

저장소 루트(`synapse-kit/`)에서는 Bun 스크립트로도 바로 실행할 수 있습니다:
```powershell
bun run lang:verify      # selfhost/snc_self.sn 엄격 검증
bun run lang:check       # 증분 체크
bun run lang:test        # stdlib 단위 테스트 실행
bun run lang:bootstrap   # 3단계 고정점 셀프호스팅 부트스트랩
bun run lang:lsp         # 0-Dep 순수 .sn LSP 서버 기동 (stdio JSON-RPC 2.0)
```

---

## 💻 CLI 명령어 레퍼런스

| 명령어 | 설명 |
| :--- | :--- |
| `snc init [dir]` | `synapse.toml`과 기본 `src/main.sn` 프로젝트 생성 |
| `snc build <in.sn> [--target <t>] [--debug] [--emit-map <m.json>] [-o <out>]` | 네이티브 `.exe`/`.dll`, Linux ELF64, WASM, `.snb` 바이트코드 빌드 |
| `snc run <in.sn> [--vm] [--sandbox] [--allow-effects=...] [--max-steps=N] [--leak-fail] [--json]` | 네이티브 또는 세대-태그 안전 바이트코드 VM 즉시 실행 |
| `snc check <in.sn> [--strict\|--own-strict] [--json] [--no-cache]` | 증분 구문·타입·효과·메모리 소유권 v2(8대 위반 + AI Fix-It JSON) 검사 |
| `snc verify <in.sn> [--strict]` | 보안(0 나눗셈·효과 격리) + 관계형 SMT 사후조건 계약 검증 |
| `snc test <test.sn> [--vm] [--sandbox] [--leak-fail] [--json]` | `fn test_*()` 자동 실행 (VM 모드: SNN 예측 정렬 + 누수 감사 + 시계열 기록) |
| `snc eval "<expr>" [--json] [--sandbox]` | 파일 없이 바이트코드 VM으로 표현식 즉시 평가 |
| `snc repl` | 파이썬 스타일 대화형 셸 (`let`/`fn` 상태 유지, `:reset`, `:quit`) |
| `snc vm-rpc` | AI 에이전트·MCP용 상주 NDJSON JSON-RPC 워커 (`eval`/`run`/`test`/`check`/`shutdown`) |
| `snc evolve <status\|report\|seeds\|rollback\|reset>` | 시계열 원장, 정수 EMA 회귀 경보, 반례 자동 면역화, TS-PGO 핫스팟 조회 |
| `snc snn <status\|predict <f>\|train\|reset>` | 결정론적 Q16.16 LIF+STDP SNN 테스트 예측 정렬·티어 판정·오프라인 학습 |
| `snc cimport <hdr.h> --dll <lib.dll> [-o <out.sn>]` | C 헤더(`.h`) → `extern "C"` `.sn` 바인딩 자동 생성 (가변인자 `...` 포함) |
| `snc rsimport <lib.rs> --dll <crate.dll> [-o <out.sn>] [--shim <bridge.rs>]` | Rust 크레이트 → `extern "Rust"` + `catch_unwind` 패닉 안전 `cdylib` 브리지 생성 |
| `snc cppimport <hdr.hpp> --dll <lib.dll> [-o <out.sn>] [--shim <bridge.cpp>]` | C++ 클래스·네임스페이스 → `extern "C++"` + `try/catch` 예외 안전 브리지 생성 |
| `snc bindgen <in.sn> --tauri --dll <name.dll> [-o <dir>]` | Tauri v2용 PE32+ DLL + SHA-256 검증 + `sn_ipc.ts` + `sn-capabilities.json` 생성 |
| `snc pkg <list\|add\|sync\|lock\|verify>` | 의존성 목록·추가·원격 Git 동기화·SHA-256 락파일(`synapse.lock`) 생성 및 변조 검증 |
| `snc hash <file>` | 0-Dep FIPS 180-4 SHA-256 해시 및 바이트 크기 출력 |
| `snc trace <bin.sndbg.json> <rva>` | 크래시 RVA/오프셋을 소스 함수명·줄 번호(`fn=... \| line=... \| off=+...`)로 역추적 |
| `snc lsp` | 0-Dep stdio JSON-RPC 2.0 언어 서버 (진단·호버·정의 이동·자동완성, `16 MiB` DoS 상한) |
| `snc bootstrap` | 3단계 셀프호스팅 컴파일 및 `Stage2 == Stage3` 바이트 고정점 검증 |
| `snc clean` | 빌드 캐시 및 임시 아티팩트 정리 |

---

## 🎯 타깃별 빌드 가이드

```powershell
# 1. Windows x86-64 실행 파일 (PE32+, ASLR/DEP/HighEntropyVA, 기본값)
snc build examples\v1_showcase.sn -o app.exe

# 2. Windows x86-64 동적 라이브러리 (PE32+ DLL, .edata 내보내기 + 다중 .idata 정적 임포트)
snc build examples\tauri_core_demo.sn --target native-dll -o core.dll

# 3. Linux x86-64 정적 PIE 실행 파일 (외부 로더 0%, 커널 syscall 직결)
snc build examples\bench_vs_rust.sn --target elf64 -o bench_linux

# 4. Linux x86-64 동적 링크 ELF64 PIE (libc.so.6 / libm.so.6 / 커스텀 .so 호출, System V AMD64 ABI)
snc build linux_app.sn --target elf64-dyn -o linux_app

# 5. Linux x86-64 공유 라이브러리 (.so, ET_DYN + SysV ABI export 썽크 + DT_HASH)
snc build examples\tauri_core_demo.sn --target elf64-so -o libcore_demo.so

# 5. WebAssembly 1.0 MVP 모듈 (.wasm, Bun/브라우저/Wasmtime 직접 실행)
snc build math_mod.sn --target wasm -o math_mod.wasm

# 6. OS 공용 바이트코드 모듈 (.snb, VM 즉시 실행용)
snc build app.sn --target bytecode -o app.snb
```

---

## 🧠 v1.1.0 핵심: Better-Than-Rust 메모리 소유권 · VM · 시계열 · SNN

### 1. 제로 라이프타임(`'a` 제거) 메모리 소유권 v2
- **`let own` + RAII Auto-Drop / `move` / `drop`**: 스코프 탈출·조기 `return` 직전 자동 해제, 8대 정적 위반(`E_OWN_USE_AFTER_MOVE`, `E_OWN_USE_AFTER_DROP`, `E_OWN_DOUBLE_FREE`, `E_OWN_BORROW_MUT_CONFLICT`, `E_OWN_BORROW_ALIAS_CONFLICT`, `E_OWN_MUTATE_WHILE_BORROWED`, `E_OWN_REGION_ESCAPE`, `E_OWN_MAYBE_MOVED`)을 AI Fix-It JSON(`--json`)으로 즉시 차단
- **필드 단위 분리 차용 + NLL-Lite**: `&mut p.a`와 `&mut p.b` 동시 가변 차용 허용 + 마지막 사용 직후 자동 차용 해제
- **중첩 `region r(cap) { ... }`**: 10개 x86-64 명령어 O(1) 인라인 범프 할당 + 탈출 정적 차단 + 블록 종료 일괄 해제

### 2. 세대-태그 안전 바이트코드 VM + AI 샌드박스 + 시계열 + Q16.16 SNN
```powershell
# Miri급 세대-태그 힙 가드(UAF/Double-Free/OOB/누수 0건 강제) + SNN 예측 테스트 정렬
snc test --vm --sandbox --leak-fail --json tests\ownership_v2_test.sn

# 한 줄 평가 / 파이썬식 REPL / AI 상주 JSON-RPC 워커
snc eval "100 / 4 + 17" --json
snc repl
snc vm-rpc

# 시계열 EMA 성능·누수 회귀 분석 & Q16.16 SNN 테스트 우선순위 예측
snc evolve status
snc evolve report
snc snn predict tests\ownership_v2_test.sn
```

### 3. Rust `-O3` 대비 실측 비교 벤치마크 (Windows x86-64, 동일 머신 중앙값)

| 항목 | Synapse v1.4.0 | **Synapse v1.5.0 (`snc_opt`)** | Rust (`rustc -O3 target-cpu=native`) | 비교 |
| :--- | :---: | :---: | :---: | :---: |
| **단일 파일 컴파일 속도** | 34 ms | **24 ms** | 1,049 ms | **43.7× 빠름** |
| **자가 컴파일 (`snc_self`, 19모듈)** | 16,812 ms | **5,531 ms** | — | **3.04× 자가 가속** |
| **7-GPR 핫 루프 (1억 회, 체크섬 `663136429`)** | 156 ms | **16 ms** | 16 ms | **v1.4.0 대비 9.75× · Rust `-O3` 동률** |
| **소형 리프 함수 호출 (5천만 회)** | 375 ms | **109 ms** | 46 ms | **v1.4.0 대비 3.44× 가속** |
| **순수 스칼라 `f64` Biquad+Clipper (1천만 회)** | 360 ms | **94 ms** | 34 ms | **v1.4.0 대비 3.83× 가속** |
| **벤치마크 3종 총합** | 891 ms | **219 ms** | 96 ms | **v1.4.0 대비 4.07× 가속** |
| **100만 회 구조체 할당·연산·해제** | `region` 0 ms | **`region` 0 ms** (5 KB) | `Box::new` 31 ms | **30×+ 빠름**, `'a` 0글자 |
| **2억 MAC DSP FIR (4096-tap × 50k)** | AVX2+FMA3 16 ms | **AVX2+FMA3 16 ms** (12.8 GMAC/s) | 78 ms | **4.88× 빠름** |
| **10-Band Stereo EQ (64s × 200k)** | 0.86 µs / 5.23 µs | **64-bit 0.86 µs/blk · 128-bit `dd128` 5.23 µs/blk** | 2.14 µs/blk (64-bit) | **64-bit 2.49× 빠름 · 128-bit `-638 dB`** |
| **내장 Q16.16 SNN 추론 (16→16→4, T=8)** | 16 µs / call | **16 µs / call** | — | 외부 ML 라이브러리 0% |

### 4. v1.2.2 프로덕션 하드닝 · Lock-free Atomic · AVX2/128-bit FMA3 SIMD · 자동 SSE2 폴백
- **CPUID 런타임 자동 감지 + 순수 SSE2 폴백**: `cpu_features()`(프로세스당 1회 CPUID+XGETBV 프로브, `.idata` ~1ns 캐시) 및 `cpu_set_features(mask)` 내장. AVX2/FMA3 미지원 구형 x86-64 CPU에서도 9종 SIMD·128-bit 커널이 크래시 없이 순수 SSE2(Dekker/Veltkamp 무오차 `TwoProd` + Knuth `TwoSum` 포함)로 자동 폴백됩니다.
- **PE32+ DLL 기본 런타임 100% 보장**: `--target native-dll` 빌드가 `extern "C"` 유무와 무관하게 항상 `KERNEL32.dll` 19개 기본 런타임(`HeapAlloc`/`HeapFree`/`region`/`str_cat`/CPUID 캐시)을 포함한 4섹션 PE32+ DLL을 생성합니다.
- **Lock-free Atomic 내장**: `atomic_load`, `atomic_store`(`xchg`), `atomic_add`(`lock xadd`), `atomic_cas`(`lock cmpxchg`), `atomic_fence`(`mfence`) + 64B 캐시라인 분리 무잠금 SPSC 링버퍼([std/atomic.sn](./std/atomic.sn))
- **SSE2 / AVX2 / 128-bit FMA3 SIMD 내장**: `f64_fma`, `simd_f32x4_add|mul`, `simd_f32x8_add|mul|fma`, `simd_f32_dot`, `simd_f32_gain`, `simd_f32_mac_buf`, `simd_biquad_stereo_f32` (`f64x2`), **`simd_biquad_stereo_dd128` (128-bit Double-Double, 106-bit 가수, `-638 dB` 노이즈 플로어)** + [std/f128.sn](./std/f128.sn)
- **실시간 오디오 DSP ([std/audio.sn](./std/audio.sn))**: Win32 `VirtualLock` 물리 RAM 고정 + Windows MMCSS `Pro Audio` 실시간 스레드 등록 + Biquad IIR 필터
- **7-Suite 통합 회귀·퍼징 검증**: [tests/hardening_suite_test.sn](./tests/hardening_suite_test.sn)(CPUID SSE2 폴백 동등성·결정론적 퍼징 100회·스트레스) 및 [tests/dll_runtime_host_test.sn](./tests/dll_runtime_host_test.sn) 포함 VM+Native 전 항목 통과.

### 5. v1.3.0 컴파일러 건전성 · 보안 타입 · Linux 풀 런타임 · DX 업그레이드
- **줄·열·소스 스니펫 에러 진단 & CLI `--help`/`--version`**: 모든 컴파일 오류가 `[snc] error[E49] line L:C: ...` 형식과 소스 발췌로 출력됩니다.
- **정적 타입(`E49`) · CaMeL 보안 타입(`E81`/`E82`) · Enum `match` 완전성(`E83`)**: `Tainted<T>` 싱크 유출 차단, `Secret<T>` 출력 유출 차단, `struct`/`enum`/`f64` 정적 타입 검사, 열거형 `match` 누락 배리언트 차단.
- **소유권 v2 & 기호 구간 SMT 검증기 하드닝**: `while`/`for` 루프 2-Pass 이동·이중해제 탐지, `else if` 합류, 암묵적 `own` 이전, 필드/`mem_set_i64` 리전 탈출 차단, `requires` 호출 지점 검증(`V=73`) 및 `--strict` 미증명 사후조건 차단(`V=72`).
- **Linux x86-64 커널 Syscall 풀 런타임 & WASM 개선**: `elf64`/`elf64-dyn`에서 `SYS_mmap`/`munmap` 힙 할당·파일 I/O·`/proc/self/cmdline`·`PT_GNU_STACK` NX 헤더 지원; `wasm`에서 `&&`/`||` 단락 평가·`break`/`continue`·`clamp`·선형 메모리 지원.
- **표준 라이브러리 확장 & LSP/CI 강화**: `std/https.sn` 누수·경계 버그 수정 및 범용 `https_request` 추가, `std/own.sn` 스레드 안전 `Arc`, [std/json.sn](./std/json.sn), [std/rand.sn](./std/rand.sn), `std/str.sn` 확장, LSP 줄/열 진단·소유권/계약 실시간 검사, GitHub Actions CI 통합.

### 6. v1.5.0 최적화 패스 (`selfhost/snc_opt.sn`)
- **루프 가중치 7-GPR 선형 레지스터 할당기**: 루프 중첩 깊이 가중치(`1 / 16 / 256 / 1024`) 기반으로 함수당 상위 6~7개 핫 정수·포인터 변수를 칼리-세이브 GPR(`rbx, r12..r15, rsi, rdi`)에 승격하며, `f64` 지역 변수는 L1 `[rbp+disp]`에 유지해 GPR↔XMM 도메인 크로싱을 제거합니다. `elf64-dyn`/`elf64-so` 및 나눗셈·외부 호출 함수에서는 `rdi`를 자동 보존합니다.
- **소형 비재귀 함수 자동 인라이닝 (v1.4.0 보안·계약·제네릭 가드 포함)**: `arity <= 4`, `3 <= blen <= 40` 순수·메모리 소형 함수(깊이 `< 2`)를 무스택 프레임으로 인라이닝하며, 제네릭/보안 타입(`Tainted`/`Secret`/`Trusted`)/계약(`requires`/`ensures`)/`match`/`trait`/`impl` 함수는 정적 안전을 위해 자동 제외합니다.
- **순수 XMM `f64` 표현식 트리 평가기 & `i64` 고속 경로**: 중첩 `f64_add/sub/mul/div/lt/eq/from_i64` 트리를 `xmm0..xmm5` 내부에서 스택 스필 없이 직접 평가하며, `* 3/5/9` 1사이클 `lea`, 64비트 상수/레지스터 `imul`, 비트연산·비교 무스필 고속 경로를 생성합니다.

---

## ✍️ 언어 문법 요약

실행 가능한 전체 예제는 [examples/v1_showcase.sn](./examples/v1_showcase.sn)에서 바로 실행(`snc run examples\v1_showcase.sn`)해 볼 수 있습니다.

```synapse
extern "C" from "msvcrt.dll" {
  fn strlen(s: i64) -> i64;
  fn qsort(base: i64, num: i64, size: i64, cmp: i64) -> i64;
}

struct Vec2 {
  x: f64,
  y: f64,
}

impl Vec2 {
  pub fn new(x: f64, y: f64) -> Vec2 effects { mem } {
    return Vec2 { x: x, y: y };
  }
  pub fn norm_sq(self) -> f64 effects { mem } {
    return self.x * self.x + self.y * self.y;
  }
  pub fn drop(self) -> i64 effects { mem } {
    mem_free(self);
    return 0;
  }
}

enum Action {
  Add(i64, i64),
  Mul(i64, i64),
}

fn identity<T>(v: T) -> T effects { pure } {
  return v;
}

// 관계형 계약: snc verify --strict 가 사후조건을 정적으로 검증
pub fn safe_limit(x: i64, limit: i64) -> i64
  ensures { result <= limit }
  effects { pure }
{
  return clamp(x, 0, limit);
}

pub fn main() -> i32 effects { io, ffi, mem } {
  // owned RAII (함수 종료 시 Vec2::drop 자동 호출) + defer LIFO 정리
  owned let v = Vec2::new(3.0, 4.0);
  defer { print_i64(999); }
  print_i64(f64_to_i64(v.norm_sq())); // 25

  // 열거형 패턴 매칭
  let act = Action::Mul(6, 7);
  let mut res = 0;
  match act {
    Action::Add(a, b) => { res = a + b; },
    Action::Mul(a, b) => { res = a * b; },
  }
  print_i64(identity(res)); // 42

  // for ..= / break / continue
  let mut sum = 0;
  for i in 1..=10 {
    if i > 6 { break; }
    if i % 2 != 0 { continue; }
    sum = sum + i;
  }
  print_i64(sum); // 12

  // 배열 리터럴 + 인라인 람다로 C qsort 직접 호출
  let arr = [30, 10, 20];
  qsort(arr, 3, 8, |pa, pb| mem_get_i64(pa, 0) - mem_get_i64(pb, 0));
  print_i64(arr[0] * 100 + arr[1] * 10 + arr[2]); // 1230

  // 문자열 연결 + str_from_i64
  print_i64(strlen("Synapse-v1.0:" + str_from_i64(safe_limit(99, 50)))); // 15
  return 0;
}
```

### 효과(Effect) & 소유권 규칙
- **`effects { ... }`**: `pure`, `io`, `fs_read`, `fs_write`, `shell`, `ffi`, `mem` 중 실제 사용하는 권한을 명시해야 합니다. 미선언 함수에서 `extern "C"`, 파일 I/O, 원시 메모리 호출 시 컴파일 타임에 차단됩니다.
- **`owned let` + `move(x)`**: `owned let` 변수는 스코프 종료 시 `drop` 또는 `mem_free`를 자동 호출합니다. `move(x)`로 소유권을 이전한 뒤 `x`를 다시 읽으면 컴파일 에러(`ERR 48`)로 Use-After-Move를 차단합니다.

---

## 🔗 C · C++ · Rust · Linux `.so` 호환 가이드

### 1. C 라이브러리 (`.h` 자동 임포트 · 가변인자 · 값 전달 구조체)
```powershell
snc cimport api.h --dll mylib.dll -o mylib_bind.sn
```
- 최대 **12인자**, `i32`/`i64`/`f64`/`f32`(XMM) 인자·반환, 가변인자(`...`, 예: `sprintf`/`printf`), 콜백(`fn_addr(cb)` 또는 인라인 `|a, b| ...`), 4B/8B C 구조체 값 전달(`pack_u8_4`, `pack_u32_2`, `unpack_lo32`, `unpack_hi32`)을 지원합니다.
- 실전 예제: [examples/c_interop_demo.sn](./examples/c_interop_demo.sn)

### 2. Rust 크레이트 (`snc rsimport`)
```powershell
# 일반 pub fn + &str / String / Option<i64> / Result<i64, _> 자동 브리지 생성
snc rsimport src\lib.rs --dll my_crate.dll -o rs_bind.sn --shim src\sn_shim.rs
rustc --crate-type=cdylib -O src\lib.rs -o my_crate.dll
```
- 모든 Rust 브리지 함수에 `std::panic::catch_unwind` 패닉 방화벽을 자동 삽입하여, Rust 패닉이 FFI 경계를 넘어 `.sn` 프로세스를 중단시키지 않습니다.

### 3. C++ 클래스 · 네임스페이스 · 맹글링 심볼 (`snc cppimport`)
```powershell
# class 생성자(<Cls>_new), 소멸자(<Cls>_delete), public 메서드, std::string 자동 브리지
snc cppimport geom.hpp --dll geom.dll -o geom_bind.sn --shim geom_shim.cpp
g++ -shared -O2 geom_shim.cpp -o geom.dll -static-libgcc -static-libstdc++
```
- 모든 C++ 브리지 함수에 `try { ... } catch (...)` 예외 방화벽을 자동 삽입합니다.
- 브리지 없이 C++ 맹글링 심볼을 직접 정적 임포트하는 것도 가능합니다:
  ```synapse
  extern "C++" from "my_cpp.dll" {
    fn add_mangled(a: i32, b: i32) -> i32 as "_ZN10direct_cpp11add_mangledEii";
  }
  ```

### 4. Linux `.so` 동적 라이브러리 (`--target elf64-dyn`)
```synapse
extern "C" from "libc.so.6" {
  fn strlen(s: i64) -> i64;
  fn c_abs(x: i32) -> i32 as "abs";
}
extern "C" from "libm.so.6" {
  fn pow(x: f64, y: f64) -> f64;
}
```
```powershell
snc build linux_app.sn --target elf64-dyn -o linux_app
```

---

## 📚 표준 라이브러리 (`std/`)

| 모듈 | 역할 |
| :--- | :--- |
| [std/vec.sn](./std/vec.sn), [std/map.sn](./std/map.sn), [std/str.sn](./std/str.sn), [std/collections.sn](./std/collections.sn) | 동적 배열, 정수/문자열 해시맵(`StrMap`), 문자열 유틸리티, 제자리 퀵소트·이진탐색 |
| [std/path.sn](./std/path.sn), [std/utf8.sn](./std/utf8.sn), [std/env.sn](./std/env.sn), [std/json.sn](./std/json.sn), [std/rand.sn](./std/rand.sn) | Path Traversal 방어 경로 유틸, RFC 3629 엄격 UTF-8, CLI/환경변수, JSON 파서, XorShift64* 난수 |
| [std/arena.sn](./std/arena.sn), [std/own.sn](./std/own.sn), [std/result.sn](./std/result.sn) | 선형 아레나, 1급 소유권(`OwnBox`·`Rc`·`Arc`·`Region`), 결과 헬퍼 |
| [std/snn.sn](./std/snn.sn) | 1급 결정론적 Q16.16 SNN(`snn_new`·`snn_step`·`snn_reward_stdp`) |
| [std/atomic.sn](./std/atomic.sn), [std/simd.sn](./std/simd.sn), [std/audio.sn](./std/audio.sn), [std/f128.sn](./std/f128.sn) | Lock-free Atomic & SPSC, AVX2/128-bit FMA3 SIMD, `VirtualLock`+MMCSS 오디오, 128-bit Double-Double (`-638 dB`) |
| [std/math.sn](./std/math.sn), [std/float.sn](./std/float.sn) | 정수·부동소수점 수학 함수 |
| [std/sanitize.sn](./std/sanitize.sn), [std/policy.sn](./std/policy.sn) | Taint 정제 및 보안 정책 헬퍼 |
| [std/ffi.sn](./std/ffi.sn) | 동적 DLL 안전 호출(`dll_call0`~`8`, `dll_call_f64_1`~`4`) |
| [std/thread.sn](./std/thread.sn), [std/sync.sn](./std/sync.sn) | Win32 OS 멀티스레드(`CreateThread`) · `CriticalSection` 뮤텍스 · 슬립 |
| [std/net.sn](./std/net.sn), [std/net_posix.sn](./std/net_posix.sn), [std/https.sn](./std/https.sn) | Win32 TCP 클라이언트·서버·DNS(`getaddrinfo`), Linux POSIX 소켓, `winhttp.dll` 네이티브 TLS 1.2/1.3 HTTPS |

> 💡 **VS Code 확장**: [editors/vscode/](./editors/vscode)에 `npm install` 없이 바로 쓸 수 있는 `.sn` 문법 강조 + `snc lsp` 연동 확장이 포함되어 있습니다.

---

## 🔍 디버깅 · 계약 검증 · 패키지 락파일

```powershell
# 1. 디버그 심볼 생성 및 크래시 RVA 역추적
snc build app.sn --debug -o app.exe
snc trace app.exe.sndbg.json 0x1D4F
# 출력 예: [snc trace] fn=main | line=43 | off=+16

# 2. 관계형 계약 & 보안 정적 검증
snc verify app.sn --strict
# 위반 예: ensures { result <= limit } 불일치 시 ERR V=72 차단

# 3. 의존성 추가 · 원격 Git 동기화 · SHA-256 락파일 검증
snc pkg add mylib ./libs/mylib
snc pkg add remote_dep https://github.com/org/repo.git
snc pkg sync       # .synapse_deps/<name> 안전 클론
snc pkg lock       # synapse.lock SHA-256 기록
snc pkg verify     # 1바이트라도 변조되면 ERR L=7 차단
```

---

## 🔁 3단계 셀프호스팅 부트스트랩

컴파일러 소스는 전부 [selfhost/](./selfhost) 아래 19개 순수 `.sn` 모듈(`snc_opt.sn` 포함)로 구성되어 있습니다. 컴파일러를 수정한 뒤 아래 명령 한 줄로 3단계 고정점(`Stage2 == Stage3`)을 검증할 수 있습니다:

```powershell
.\bin\snc.exe bootstrap
# [bootstrap] FIXED-POINT OK 2544640B (SHA256: 17D33502...52307F7)
```
