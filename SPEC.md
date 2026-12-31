# Synapse Lang (`.sn` v9.0.0 — 5 MiB Frontier) 정식 언어 명세 (`SPEC.md`)

> **버전**: 9.0.0 (5 MiB Frontier — 0-Dep 크로스-OS 4대 아키텍처 네이티브 셀프호스팅 `snc` v9.0.0 — **`2.18 MiB` (`2,289,152 B`, 5 MiB 상한 대비 `2.82 MiB` 여유)** · `1,372 fns | smt=0 | 0 unsafe | 0 O3 폴백` · 값 타입 `struct`/`enum`/`Vec<T>` · 1급 튜플 & 패턴 매칭 2.0 · 트레이트 기본 메서드/연산자 오버로딩/`Display`/`Iterator` · 64-캡처 `FnMut` & 1급 `String` · 통합 HIR & `#[packed]` · 0-Shell `-j N` 병렬 실행 & `b7` 함수 단위 증분 SMT 캐시 · SMT 2.0 옥타곤 & 자동 루프 불변식 · 네이티브 DWARF v5 / MSF 7.0 PDB / CodeView v2 · `snc fmt` 임포트 정렬 & `snc lint` (`L01`–`L05`, `--fix`) · 워크스페이스 LSP 3.0 · 69종 표준 라이브러리 · `.snmir` v2 SHA-256 이중 구현 검증)
> **원칙**: 외부 런타임/LLVM/Cargo 의존성 **0%**, 셀프호스팅 x86-64(PE32+/ELF64/RELRO-DYN/SO) · AArch64(Linux ELF64 `ET_DYN` PIE `arm64-linux` / macOS Apple Silicon 14-Cmd 16KB `__DATA`+`__bss` + 다중 페이지 SHA-256 CodeDirectory Mach-O `arm64-macos`) · WebAssembly 1.0 + Import/Table/Elem/`call_indirect` + SIMD128 + WASI Preview 2 WIT/ESM · 세대-태그 안전 바이트코드 VM 쿼드 백엔드.

---

## 1. 아키텍처 개요

| 계층 | 구현 경로 | 역할 |
|---|---|---|
| **셀프호스팅 컴파일러 (`snc`)** | `selfhost/snc_self.sn` + 41개 모듈 | Windows 3단계 고정점(`SHA256(snc2) == SHA256(snc3)`) 및 Linux/macOS 크로스-OS 고정점 자가 빌드 네이티브 컴파일러 + 값 타입(`snc_value_types.sn`), 패턴 2.0/튜플(`snc_pat_tup.sn`), 연산자/Iterator(`snc_op_iter.sn`), `FnMut`/String(`snc_clos_str.sn`), `#[packed]`(`snc_packed.sn`), 0-Shell `-j N` 병렬 & `b7` 캐시(`snc_inc_par.sn`), `snc lint`(`snc_lint.sn`), `snc fmt`(`snc_fmt.sn`), `snc box`(`snc_box.sn`) |
| **타깃별 Slab+FreeList 메모리 런타임** | `snc_runtime_x64.sn`, `snc_arm64.sn`, `snc_wasm.sn`, `snc_self.sn` | Linux x86-64 / ARM64 7-사이즈 클래스(32..2048B) O(1) Slab+FreeList + 원자적 스핀락 + Linux 간접 함수 호출(`dll_call0..4`) + ELF 실행 권한(`0755`) 자동 설정 + WASM 전체 Free-List 순회 재사용 + REPL/RPC `ctx_reset(c)` 무누수 재사용 |
| **SSA `-O3` & 자동 벡터화** | `snc_ssa.sn`, `snc_ssa_opt.sn`, `snc_regalloc.sn`, `snc_autovec.sn`, `snc_pgo_lto.sn` | Braun SSA IR, 비탈출 Struct SROA, `enum`/`match`(`E83` 전수 검사)/안전 `let own` 자동 해제 및 배열 리터럴/인덱싱(`arr[i]`) 네이티브 SSA-O3 + ARM64 `LOAD_OFF`/`STORE_OFF`, GVN/LICM/If-Conversion/DCE, 14 GPR / 16 XMM 선형 스캔 RegAlloc, AVX2 256-bit 자동 벡터화, LTO/DFE & PGO |
| **조건부 컴파일 · 제네릭 · Trait 2.0 · Async · 매크로** | `snc_cfg.sn`, `snc_generics.sn`, `snc_traits.sn`, `snc_async.sn`, `snc_macro.sn` | `#[cfg(target_os/target_arch/target_env/all/any/not(...))]` 조건부 컴파일, 풀 제네릭 모노모피제이션, Trait Bounds(`E84`), 연관 타입, `dyn Trait`, 임의 중첩 `while`/`if`/`else`·다중 `.await`·조기 `return`·`pub async fn` 지원 스택리스 `async fn` + `.await` 경계 차용 차단(`E87`), `macro_rules!`, `#[derive(...)]` |
| **SMT 2.0 (옥타곤·자동 루프 불변식) & 독립 Micro-TCB** | `snc_verify_smt.sn`, `snc_tcb_kernel.sn`, `snc_inc_par.sn` | 16,384 엔트리 환경 + 128-간선 5-Hop 차분 그래프 + 옥타곤 합 제약(`x + y <= c`/`>= c`) + 2-Pass 자동 루프 불변식 추론(`i >= 0 && i < n && acc >= 0`) + 증명 기반 BCE, `b7` 함수 단위 SHA-256 증분 캐시 및 0-캐시 독립 검증 + SHA-256 `verdict.assumptions.json` |
| **표준 라이브러리 (`std/`)** | `std/handle.sn`, `std/ring.sn`, `std/sync.sn`, `std/env.sn`, `std/thread.sn`, `std/net.sn`, `std/async_rt.sn` | `#[cfg]` 통합 크로스플랫폼 `std/sync`·`env`·`thread`·`net`·`async_rt`(취소 안전 재귀 `fut_free`), 64-bit `GenHandle` & No-OOM `SlotPool`, 128B `CachePadded` Lock-Free MPMC `BoundedRing` & 비재귀 배압, IEEE 754-2008 정밀 `f64_min/max_precise`, 64-bit SplitMix64 인터리브드 `Map`, `try_get`/`try_pop` |
| **Opaque 듀얼해시 캐시** | `snc_tcb_kernel.sn` + `snc_self.sn` | 엔트리 `body_sha256` + 의존 모듈 공개 `interface_sha256`(함수 본문 불투명) + 타깃 키(`b3:`) 증분 캐시 |
| **세대-태그 안전 VM** | `selfhost/snc_vm.sn` | `.snb` v4(1024 로컬 슬롯, `ADD_LOC_IMM`/`ADD_LOC_LOC`/`BLT_LOC_LOC_JZ`/`BLE_LOC_LOC_JZ` 슈퍼인스트럭션), UAF/Double-Free/OOB/OOM/Leak 실시간 탐지, AI 샌드박스(`--sandbox`, `--max-steps`), REPL, NDJSON `vm-rpc` |
| **WebAssembly 백엔드** | `selfhost/snc_wasm.sn` | Import 섹션(ID 2, `extern "wasm"`), `funcref` Table(ID 4)/Elem(ID 9) + `fn_addr`/`call_indirect(0x11)`, 배열 리터럴/인덱싱(`arr[i]`/`arr[i]=v`), `impl` 메서드 호출, Data 섹션(ID 11) 힙 메타 상시 초기화 & 쓰기 보호 가드, SIMD128 `f64x2`/`f32x4`, WASI Preview 2 WIT(`f64`/`f32`/`s64`) & ESM 바인드젠(`--emit-wit`) |
| **대수적 이펙트 · CTFE · Quick-Specialize** | `snc_effects.sn`, `snc_ctfe.sn`, `std/effects.sn` | `effect`/`eff fn`/`perform`/`handle ... with ...`/`resume`/`resume_clone`/`abort`(16파라미터·8인자·`f64`/`Secret`/`Tainted` 보존, `E97`–`E99`) + 자동 이펙트 정합 파이버 스케줄러(`fiber_sched_step`/`fiber_sched_run`), 내장 VM 샌드박스 기반 `const fn`/`const_table` CTFE(`E100`–`E101`), 고차 `fn_addr` 상수 전문화(`quick-specialize`) |
| **LSP 3.0 · 포매터 · 린터 · 컨테이너 · DWARF v5 / PDB MSF 7.0 · DAP · `sn-sec`** | `snc_lsp.sn`, `snc_fmt.sn`, `snc_lint.sn`, `snc_box.sn`, `snc_dwarf_pdb.sn`, `snc_debug.sn`, `snc_dap.sn`, `tools/sn_sec/` | 워크스페이스 LSP 3.0(`signatureHelp`, `semanticTokens/full`, 64문서 형제 `use` 자동 색인, 실행 가능 `WorkspaceEdit` Quick Fix, `formatting`), `use` 정렬 `snc fmt`, `snc lint`(`L01`–`L05`, `--fix`, `--json`, `--deny-warnings`), OS 네이티브 격리 `snc box`, DWARF v5(`DW_TAG_structure_type`/`DW_OP_fbreg`) + CodeView v2(`.cv.json`) + MSF 7.00 PDB(`TPI` + `S_REGREL32`), DAP 라이브 디버거, 0-Dep `sn-sec` 보안 스캐너 |
| **레퍼런스 TCB (`crates/`)** | `crates/sn-core`, `sn-mir`, `sn-verify` | 순수 Rust `std` 독립 검증 레퍼런스 커널 (`verdict.assumptions.json` 규격 호환) |

---

## 2. 어휘 및 타입 시스템

### 2.1 기본·복합 타입
- **스칼라**: `i32`, `i64`, `u64`, `f32`, `f64`, `bool`, `Str`, `void`
- **사용자 정의·편의 문법**: `struct S { ... }`, `enum E { A, B(i64) }`, `trait T { ... }`, `impl [T for] S { ... }`, `const NAME: T = expr;`, `f"..."` 타입 인식 문자열 보간(`:s`/`:d`/`:x`/`:b`/`:f`/`:.N`, `Secret<T>` `E82` 차단), 일반화 `if let` / `else if let` / `while let` 패턴 매칭
- **제네릭**: 함수/메서드/구조체/열거형 타입 파라미터 `<T>` 다중 패스 단형화, `where` 트레이트 바운드(`E102`), 제네릭 표준 컬렉션 `Vec<T>` / `Map<K, V>` / `Option<T>` / `Result<T, E>` (0-박싱)
- **보안 정보흐름 타입 (CaMeL)**:
  - `Tainted<T>`: 외부 비신뢰 입력. `sanitize_i32` 또는 `Trusted<T>` 승격 없이 I/O·FS·Shell·FFI 싱크 또는 일반 파라미터로 흐르면 컴파일 차단 (`E81`, `SN-TAINT-001`).
  - `Secret<T>`: 기밀 값. 출력/로그 싱크 유출 시 컴파일 차단 (`E82`, `SN-SECRET-001`).
  - `Trusted<T>`: 검증·정제 완료 값.

### 2.2 정적 건전성 규칙 및 에러 코드 (`E11`–`E101`)
- `E11` / `E12`: 미종료 블록 주석(`/*`) 및 미종료 문자열 리터럴(`"`) 렉서 오류 차단.
- `E45` (`SN-MUT-001`): 불변 `let` 바인딩 및 파라미터 대입 차단.
- `E47` (`SN-EFF-001`): 미선언 효과(`io`, `fs_read`, `fs_write`, `shell`, `ffi`, `mem`, `gc`) 호출 차단.
- `E48` / `E79` (`SN-OWN-001` / `SN-LIFE-001`): 이동 후 사용(Use-After-Move) 및 지역 변수 댕글링 참조 반환 차단.
- `E49` (`SN-TYPE-001`): `f64`/`f32`/`struct`/`enum` 정적 타입 불일치 차단.
- `E74` (`SN-TRY-001`): 미지원 표현식 위치의 후위 `?` 연산자 차단 (`let v = e?;`, `v = e?;`, `return e?;`, 단독 `e?;` 지원).
- `E75` / `E76` / `E77`: `#[never_panics]`, `#[total]`, `prove { ... }` 정적 검증 실패 차단.
- `E81` / `E82` (`SN-SEC-001` / `SN-SEC-002`): `Tainted<T>`·`Secret<T>` 및 컨테이너/참조/대입 패스트패스 경유 오염·기밀 유출 차단.
- `E83` (`SN-MATCH-001`): `enum` `match` 배리언트 누락 차단 (`_` 와일드카드 또는 전수 분기 필수).
- `E86` / `E87` / `E88` / `E89`: `--forbid-unsafe`, `.await` 경계 참조 차용, `Secret` 상수-시간 위반(분기/나눗셈/인덱스), 계층 락 데드락 역전 차단.
- `E91` / `E92` / `E94`: 동결 아일랜드 변이(`mem_freeze_ro` 런타임 트랩 `115` 포함), `gc` 이펙트 누락, `@fbip` 동적 할당 위반 차단.
- `E97` / `E98` / `E99`: 미처리 대수적 이펙트, `perform` 경계 차용, 선형 컨티뉴에이션 `k` 이중 `resume` 차단.
- `E100` / `E101`: `const fn` 비순수 연산 및 CTFE 샌드박스 트랩/한도 초과 차단.
- `E102` / `E103` / `E104`: 제네릭 `where` 트레이트 바운드 위반(`E102`), 명시적 수명 `'a` outlives/탈출 위반(`E103`), 트레이트 구현 시그니처(인자 수·매개변수/반환 타입) 불일치(`E104`).

---

## 3. 소유권 v2 · OWN-ISLAND 5계층 · RAII `provide` / `scope` (`selfhost/snc_own.sn`, `snc_island.sn`)

- **소유 바인딩**: `let own p = mem_alloc(n);` 또는 `owned let p = ...;` — 스코프·루프 반복·`break`/`continue`/`return` 탈출 시 역순 자동 `mem_free` (`Drop` 구현 시 사용자 `drop` 호출).
- **OWN-ISLAND 5계층**: 정적 FBIP(`@fbip`) · SSA 인라인 범프 Owned Island(`island_new`/`island_alloc`/`island_drop`) · 0B 헤더 Side-Bitmap Micro-GC(`effects { gc }`, `cslab_*`) · 이종 순환 도메인(`gcdom_*`) · 제로-카피 불변 Frozen Island(`freeze()`, `E91` 가변 차단).
- **RAII `provide` & 구조적 `scope`**:
  - `provide env { MemFs(fs), MockClockAt(ms), HttpLoopback(lb) } { ... }` 및 `provide inner from parent { ... }` — 전역 상태 없는 스코프 의존성 주입 및 조기 `return` 자동 해제.
  - `scope sc { fut_scope_spawn(sc, ...); ... }` — 조기 `return` 시에도 `fut_scope_free(sc)` 자동 호출로 누수 0B 보장. `async fn` 내부 `race { ... }`·`timeout(ticks, fallback) { ... }`는 논블로킹 `.await`로 자동 전개.
- **이동(Move) & 차용(Borrow)**:
  - `move(x)` 및 `own` 파라미터 전달 시 소유권 이전; 이후 재사용(UAF) 및 이중 해제(Double-Free) 정적 차단 (`E48`/`E79`).
  - `while`/`for` 루프 2-Pass 분석 + `if / else if / else` 분기 합류(`MAYBE_MOVED`) 정적 검증.
  - `&x` / `borrow(x)`(공유 차용)와 `&mut x` / `borrow_mut(x)`(배타 차용) 동시 충돌 차단.
- **리전(Region) 아레나**:
  - `region r(cap) { let p = r.alloc(sz); ... }` — O(1) 범프 할당, 블록 종료 시 일괄 해제.
  - 리전 포인터의 `return`, 외부 변수 대입, 구조체 필드(`s.f = p`), 원시 메모리(`mem_set_i64`) 탈출 정적 차단.
- **지연 실행**: `defer { ... }` — 함수/스코프 종료 시 LIFO 실행.

---

## 4. 능력 효과(`effects`) 및 계약 검증(`requires`/`ensures`)

### 4.1 효과 비트마스크
`effects { pure }` (기본값), `io`, `fs_read`, `fs_write`, `shell`, `ffi`, `mem`.  
호출자는 피호출자가 요구하는 모든 효과 비트를 선언해야 한다.

### 4.2 관계형 구간 계약 검증기 (`selfhost/snc_verify_smt.sn`)
- `requires { cond }`: 파라미터 구간 주입 및 모든 호출 지점 사전조건 검증 (`V=73`).
- `ensures { cond }`: 지역변수·`+`/`-`/`*`/`/`·`clamp`/`min`/`max`/`abs` 구간 전파 및 사후조건 증명 (`--strict` 미증명 시 `V=72`).
- **0 나눗셈 방지**: 변수 구간이 `0`을 포함하거나 `--strict`에서 비영(non-zero)이 증명되지 않은 제수 차단 (`V=71`).

---

## 5. 독립 Micro-TCB 커널 & `verdict.assumptions.json`

```bash
snc verify <file.sn> --strict --emit-verdict verdict.assumptions.json
```

- 캐시를 일절 신뢰하지 않고 원시 바이트에서 FIPS 180-4 `moduleSha256`과 `interfaceSha256`을 계산한다.
- 보안 스캔, 소유권 v2(`--strict`), 관계형 구간 SMT(`--strict`), 정적 타입/효과 검사를 모두 재수행한다.
- `extern "C"` 및 `dll_open` 경계를 `assumptions` 배열에 명시적으로 기록한다 (순수 모듈은 `assumptionCount: 0`, `assumptions: []`).
- SMT 계약 위반 시 구체 반례를 `smtWitness` 필드(`kind`, `line`, `counterexample`, `bound`)로 함께 출력한다.
- 정규 판정 다이제스트 `verdictSha256`을 포함한 `formatVersion: 1` JSON을 발행한다.

---

## 6. 선언 단위 Opaque 듀얼해시 증분 캐시 (`b6`)

`snc check` 및 `snc build --incremental`은 `.snc_cache/`에 길이-프레이밍 `b6` 키를 저장한다:
```
b6:<len>:<entry_body_sha256>:<len>:<deps_opaque_interface_sha256>:<strict>:<forbid_unsafe>:<debug>:<target>:<entry_path>
```
- 의존 모듈의 **비공개 함수 본문(`{ ... }`)·주석·공백만 변경**되면 `deps_opaque_interface_sha256`이 불변이므로 호출자는 즉시 캐시 히트(`[snc check][cache:b6] HIT`)한다.
- 의존 모듈의 `pub fn` 시그니처, `requires`/`ensures`/`effects`, `struct`/`enum`/`trait`/`impl`/`extern`/`policy`/`wire` 선언 또는 `--forbid-unsafe`/`--debug` 플래그가 변경되면 즉시 무효화되어 재검사·재컴파일한다.

---

## 7. 표준 라이브러리 (`std/` — 69종 모듈)

- **전 플랫폼 0-Dep**: `std.math`(`f64_sin/cos/tan/exp/log/pow/atan/atan2`), `std.float`(`-0.0`/NaN 안전), `std.collections`(Introsort + StrMap), `std.str`, `std.vec`(`Vec<T>`), `std.map`(`Map<K, V>`), `std.option`(`Option<T>`), `std.result`(`Result<T, E>`), `std.regex`(Thompson/Pike NFA $O(nm)$), `std.time`, `std.fs_ext`, `std.json`, `std.rand`(기각 샘플링 무편향 `rng_range` + `rng_os_u64`), `std.utf8`(`utf8_encode_checked`), `std.path`(Windows 예약 장치명·ADS·Traversal 차단), `std.own`, `std.f128`(Double-Double 106-bit), `std.simd`, `std.snn`(Q16.16 SNN), `std.container`(초경량 네이티브/VM 격리 샌드박스).
- **크로스플랫폼 통합 OS 모듈 (`#[cfg]` 기반)**: `std.net`, `std.sync`, `std.env`, `std.thread`, `std.async_rt`, `std.sqlite`, `std.audio`(WASAPI/CoreAudio/ALSA) (Windows / Linux / macOS / Static·WASM 안전 폴백 자동 분기).
- **플랫폼 전용 확장**: Windows `std.https`(WinHTTP TLS)·`std.audio`(VirtualLock + MMCSS), Linux POSIX `std.https_posix`(0-Shell `libcurl`+`fmemopen` 인메모리 TLS 1.2+)·`std.audio_posix`·`std.net_posix`·`std.thread_posix`·`std.env_posix`.

---

## 8. CLI 레퍼런스 (`snc v9.0.0 — 5 MiB Frontier`)

```bash
snc build <in.sn> [--release|-O3|-O1|-O0] [--cpu avx2|sse2] [--lto] [--pgo-gen] [--pgo-use <prof>] [--incremental] [--trace <file.json>] [--hardened] [--fuel <N>] [--icon <f.ico>] [--target native|native-dll|elf64|elf64-dyn|elf64-so|arm64-linux|arm64-macos|wasm|bytecode] [--emit-wit] [-j N|--jobs N] [-o <out>] [--debug] [--emit-map <p>]
snc run <in.sn> [--release|-O3] [--vm] [--sandbox] [--leak-fail] [--max-steps N] [--mock-time <ms>] [--json]
snc check <in.sn...> [--strict] [--no-cache] [--json] [-j N|--jobs N]
snc verify <in.sn> [--strict] [--forbid-unsafe|--require-unsafe-blocks] [--incremental] [--emit-verdict <path>] [--emit-snmir <out.snmir>]
snc test <in.sn...> [--release|-O3] [--vm] [--sandbox] [--leak-fail] [--seed <N>] [--cases <N>] [--replay <seed>] [--incremental] [--mock-time <ms>] [-j N|--jobs N]
snc fmt <path...> [--check] [--write] [--stdout]
snc lint <path...> [--fix] [--json] [--deny-warnings]
snc box check [--json]
snc box run <file.sn|bin> [--vm] [--mem-mb N] [--cpu-ms N] [--timeout-ms N] [--max-procs N] [--no-net] [--strict-isolate] [--leak-fail]
snc eval "<expr>" [--json]
snc repl | vm-rpc | lsp | dap
snc snn status|bench|compile-md|keygen|sign|verify|export-md|inspect
snc cimport | rsimport | cppimport <header> --dll <lib> [-o <out.sn>]
snc bindgen <in.sn> --tauri --dll <lib.dll> -o <dir>
snc pkg list|add|lock|verify|sync|sign|verify-sig|resolve|keygen|sign-pk|verify-pk
snc hash <file>
snc trace <file.sndbg.json> <rva>
snc bootstrap
```
