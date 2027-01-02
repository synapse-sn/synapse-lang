# ⚡ Synapse Lang (`snc`) v9.1.0 (5 MiB Frontier — Quad-Precision & Hardening)

> **100% 순수 `.sn` 자가 호스팅 시스템 프로그래밍 언어 — 듀얼 엔진(`AOT 네이티브 컴파일러` + `프로덕션 바이트코드 VM 인터프리터`), `1급 106-bit F128 · IEEE-754 수학`, `값 타입 Struct/Enum/Vec<T> · 패턴 매칭 2.0 · 1급 튜플`, `트레이트 기본 메서드 · 연산자 오버로딩 · Iterator`, `64-캡처 FnMut · 1급 String`, `0-Shell -j 병렬 실행 · b7 함수 단위 캐시`, `SMT 2.0 옥타곤 · 자동 루프 불변식`, `네이티브 DWARF v5 / MSF 7.0 PDB`, `snc fmt / lint / box · 워크스페이스 LSP 3.0` — Cargo / Rust / LLVM / MSVC 의존성 0%**  
> 🌐 **공식 사이트 & 문서 포털**: [**sn.minseok.online**](https://sn.minseok.online) ([웹 Playground (WASM)](https://sn.minseok.online/playground) · [공식 문서](https://sn.minseok.online/docs/overview) · [설치](https://sn.minseok.online/install) · [벤치마크](https://sn.minseok.online/benchmarks) · [실전 예제](https://sn.minseok.online/examples))  
> ☁️ **무설치 클라우드 IDE**: [![Open in GitHub Codespaces](https://github.com/codespaces/badge.svg)](https://codespaces.new/synapse-sn/synapse-lang)  
> 🌐 **언어 / Language**: **한국어 (Korean)** | [English (Global)](./README.md)  
> **최신 릴리즈**: [v9.1.0 (5 MiB Frontier — Quad-Precision & Hardening)](https://github.com/synapse-sn/synapse-lang/releases/tag/v9.1.0) | **npm**: [`synapse-lang`](https://www.npmjs.com/package/synapse-lang) | **VS Code Marketplace**: [`synapse-sn.synapse-snc`](https://marketplace.visualstudio.com/items?itemName=synapse-sn.synapse-snc) | **Open VSX**: [`synapse-sn.synapse-lang`](https://open-vsx.org/extension/synapse-sn/synapse-lang) | **언어 명세**: [SPEC.md](./SPEC.md)

> [!IMPORTANT]
> **v9.1.0 (106-bit 4배정밀도 `F128` & 전 코드베이스 하드닝):** 34자리 `_f128` 리터럴과 5-타겟 Double-Double 연산을 갖춘 1급 `#[value] F128`, IEEE-754 `std.math` 완전 교정, SMT 2.0 및 컴파일러·도구체인(`sn-sec`/`fmt`/`lint`/`lsp`/`dwarf`) 보안 하드닝, 69/69 크로스플랫폼 `std/` 엄격 감사(무스텁 WASAPI/CoreAudio/ALSA · X11/Cocoa/Win32 · 혼합 실수 FFI), `v9.1` WASM Playground 및 Rust Dual-TCB 실수 동등성까지 단일 바이너리에 통합하면서 실측 크기는 **`2.30 MiB` (`2,407,936 B` — 5 MiB 상한 대비 `2.70 MiB` 여유!)**를 유지합니다. 3-Stage SHA-256 고정점 · **`1,442 fns | smt=0 | 0 unsafe | 0 O3 폴백`** · **10계층 엄격 보안 감사 10/10 통과**.

> [!NOTE]
> **동명 프로젝트 구분 안내:** 이 저장소(`synapse-sn/synapse-lang`, 컴파일러 `snc`, 파일 확장자 `.sn`)는 외부 의존성 없이 자체 컴파일되는 독립 시스템 프로그래밍 언어입니다. Microsoft Azure Synapse Analytics나 동명의 다른 양자/DSL 언어("Synapse-Lang"), 그리고 `xzdes.synapse-lang` · `synapse-lang.synapse-language` 등 타 마켓플레이스 확장과는 완전히 별개의 프로젝트입니다.

`Synapse Lang`은 **Pure-VEX/FMA3/SSE2 AOT 네이티브 컴파일러**와 **프로덕션 바이트코드 VM 인터프리터(`--vm` / `--sandbox`)**를 단일 `snc` 바이너리에 통합한 0-의존성 자가 호스팅 시스템 언어입니다. **OWN-ISLAND 5계층 하이브리드 메모리**, 1급 **효과·3-Hop SMT 계약(`requires`/`ensures`/`effects`)**, **48kHz 무할당 SNN 오디오 DSP**, **Zero-WebView HTML/CSS UI**, **0-Dep RFC 8032 Ed25519 공급망 서명**을 제공합니다.  
단일 `snc` 바이너리로 **Windows x86-64 PE32+(`.exe`/`.dll`)**, **Linux x86-64 ELF64(정적 PIE / 동적 `.so`)**, **Linux AArch64 ELF64 + NEON**, **macOS Apple Silicon Mach-O 64**, **WebAssembly 1.0 + SIMD128(`.wasm`)**, **`.snb` 바이트코드**를 직접 생성합니다.

---

## 🚀 빠른 시작

### 1. 1줄 자동 설치 · 패키지 매니저 · 공식 에디터 확장

**방법 A — 1줄 공식 자동 설치 (`SHA256SUMS.txt` 자동 무결성 검증, 관리자 권한 불필요):**
```powershell
# Windows (snc.exe 다운로드 + SSE2 자동 폴백 + SHA-256 검증 + PATH & .sn/.snb 아이콘 등록)
irm https://synapse.minseok.online/install.ps1 | iex
```
```bash
# Linux x86-64 (네이티브 셀프호스팅 snc-linux-x86_64 자동 설치 + SHA-256 검증)
curl -fsSL https://synapse.minseok.online/install.sh | sh
```

**방법 B — 패키지 매니저 (Bun / npm / Scoop / WinGet):**
```powershell
# Bun / Node.js 전역 CLI 설치 (플랫폼 바이너리 자동 다운로드 & SHA-256 검증)
bun add -g synapse-lang

# Scoop 1줄 설치 (PATH 및 .sn/.snb 아이콘 자동 등록)
scoop install https://synapse.minseok.online/scoop.json
# 또는 공식 Scoop 버킷 추가 후 설치:
scoop bucket add synapse https://github.com/synapse-sn/synapse-lang
scoop install synapse

# WinGet (검증된 v1.6.0 매니페스트: packaging/winget/manifests/s/SynapseSN/SynapseLang/9.1.0)
winget validate --manifest .\packaging\winget\manifests\s\SynapseSN\SynapseLang\9.1.0
```

**방법 C — 단일 바이너리 수동 다운로드 및 공식 에디터 확장:**
[v9.1.0 (5 MiB Frontier — Quad-Precision & Hardening) 릴리즈](https://github.com/synapse-sn/synapse-lang/releases/tag/v9.1.0)에서 `snc.exe` (`2,407,936 B`, 2.30 MiB AVX2/FMA3 3-Stage 고정점), `snc-sse2.exe` (`2,405,888 B`, 0-VEX SSE2 베이스라인), `snc-linux-x86_64` (`2,402,115 B`, 정적 PIE ELF64), `snc-linux-aarch64` (`4,023,868 B`, ARM64 PIE), `snc-darwin-aarch64` (`4,038,564 B`, Apple Silicon Mach-O), 순수 `.sn` 보안 검사기 `sn-sec.exe` (`59,904 B`) / `sn-sec-linux-x86_64` (`58,288 B`) / `sn-sec-linux-aarch64` (`85,012 B`) / `sn-sec-darwin-aarch64` (`98,724 B`)를 바로 내려받아 사용할 수 있습니다.

```powershell
# SHA-256 무결성 검증 (v9.1.0 5 MiB Frontier --release 3-Stage 고정점)
Get-FileHash .\bin\snc.exe -Algorithm SHA256
# snc.exe (AVX2/FMA3):            92F19D5E94A0F017357B05CAFE13F87655BA78AFA05FFFCA6584EB30C5F03FE2
# snc-sse2.exe (SSE2 0-VEX):      36C12A7220527198441476BAA5ED16454129F27D1F2CB64B30C838AFFF98E517
# snc-linux-x86_64 (ELF64):       A121B4A1DDF18F95B38011D1887448394DFF8D27933C0E7170C624449DF7BAEE
# snc-linux-aarch64 (ARM64):      5221C12EB7E5521EB9CD450FA9D50F1C593AE362EB289E4978FB9C8792B94814
# snc-darwin-aarch64 (macOS):     C71286B27929B0A2CBA61FC613C188332255349F4F69545F96BD81DA7BE8EB31
# sn-sec.exe (Win64 0-dep):       C827A02636510D582706525CC2A0A9543039B693363B537CE2FA7D6054CCB882
# sn-sec-linux-x86_64:            ED4F17CFD5B0C0D923DAA9E4FAB3E4861E0C4F573A1245DE2DCC098C39E50861
# sn-sec-linux-aarch64:           4D8A840030C5483265764483BDBE1D47432ED604F9CB35A35390B859477A34D4
# sn-sec-darwin-aarch64:          7B849C335C464F133C0C3C3698FAC7E0826DAB189A12DE43BE0034202A4B5EFC
# sn_playground_wasm.wasm:        2636690B41D27265C02F383CD39145A55DA16632E75DEC9B175C68261F50A499

# VS Code 공식 마켓플레이스에서 설치
code --install-extension synapse-sn.synapse-snc

# Open VSX (Cursor / Windsurf / VSCodium): synapse-sn.synapse-lang
```

### 2. 프로젝트 생성 · 엄격 검증 · 빌드 및 실행
```powershell
snc init my_app
cd my_app

# 엄격 Micro-TCB 검증 (unsafe 0건, 3-Hop SMT + 소유권 + OWN-ISLAND + 효과 격리)
snc verify src\main.sn --strict --forbid-unsafe

# 프로덕션 바이트코드 VM 실행 (무제한 스텝 · 동적 힙 · 클로저 · TCO · FFI) 또는 격리 샌드박스
snc run src\main.sn --vm
snc run src\main.sn --sandbox --leak-fail

# 네이티브 릴리즈 빌드 (Pure-VEX + FMA3 + AVX2 자동 벡터화 / 구형 CPU용 --cpu sse2)
snc build src\main.sn --release --incremental --trace build_trace.json -o out\my_app.exe
snc build src\main.sn --release --cpu sse2 -o out\my_app_sse2.exe
```

### ✨ `v9.1.0` 주요 개편 사항 (106-bit 4배정밀도 `F128` & 전 코드베이스 하드닝)
- **Track A — 1급 106-bit `#[value] F128` · IEEE-754 `std.math` · 백엔드/프론트엔드 하드닝 (`std/f128.sn`, `selfhost/snc_f128.sn`)**: 0-힙 106-bit Double-Double `F128`, 34자리 `_f128`·과학적 표기 리터럴, 연산자 오버로딩(`+`/`-`/`*`/`/`/`Display`), 5-타겟 런타임 동등성(x64 FMA3/SSE2, ARM64 `FMADD`, WASM, VM), `std/math.sn` IEEE-754 완전 교정(`f64_exp` Horner 상수항 복구 등), AVX2 AutoVec 수정 및 프론트엔드 `sbuf_*` 동적 버퍼 안전화.
- **Track B — SMT 2.0 · 보안 태그 · 툴체인 하드닝 (`snc_verify_smt.sn`, `tools/sn_sec/`, `snc_fmt.sn`, `snc_lint.sn`, `snc_lsp.sn`, `snc_dwarf_pdb.sn`)**: SMT 2.0 나눗셈·종료성 건전성 보강, `Secret<T>`/`Tainted<T>` 효과·세탁 우회 경로 차단, `sn-sec v9.1.0`(18 SARIF 2.1.0 규칙) 업그레이드 및 `fmt`/`lint`/`lsp`/`dwarf` 안정화.
- **Track C — 69/69 크로스플랫폼 `std/` 동등성 & 보안 (`std/`, `tests/`)**: WASAPI/CoreAudio/ALSA 오디오 및 X11/Cocoa/Win32 UI 무스텁 완성, 혼합 정수+실수 FFI(`dll_call_i2f1`/`dll_call_i2f64` — SQLite & CoreText), Linux Seccomp-BPF 차단 시스콜 확대(`24`/`26`), 표준 `FNV-64` 오프셋(`0xCBF29CE484222325`) 통일 및 RFC 8032 Ed25519 재서명 검증, **69/69 `std/*.sn` 엄격 검증·린트 경고 0건 통과**.
- **Track D — 브라우저 WASM Playground `v9.1` 동등성 · Rust Dual-TCB 실수 IR · `std/` v9.0 현대화 (`crates/sn-playground-wasm`, `crates/sn-*`, `std/`)**: 0-외부크레이트 브라우저 WASM Playground에 `v9.0`/`v9.1` 전 기능 탑재(튜플, 패턴 매칭 2.0, 연산자 오버로딩, `String`/`str`, `FnMut`, `Iterator`, 106-bit `F128` — `23/23` 단위 테스트 통과), Rust Dual-TCB 전 크레이트 네이티브 `f64` MIR(`35/35` Dual-Verify, 불일치 `0`건), 0-힙 `#[value]` `RangeIter`/`SliceIter`/`Slice` 및 `std/str.sn`·`std/float.sn` v9.0 API 확충 — 전체 크기 **`2.30 MiB` (`2,407,936 B`)**, **`1,442 fns | smt=0`**, **10계층 엄격 보안 감사 10/10 통과**.

### ✨ 이전 마일스톤 (`v9.0.0` — 5 MiB Frontier)
- **값 타입 시맨틱 · 무힙 컨테이너 & 컴파일러 테이블 8배 확장**: 내부 심볼·AST·SSA 한도 8배 확장, `stack_alloc` + `__ptr_cast`, 다중 필드 값 `struct`·태그드 유니온 값 `enum`, 연속 값-스트라이드 `Vec<T>` · `ValOption<T>` · `ValResult<T, E>` 지원.
- **1급 튜플 & 패턴 매칭 2.0 (`selfhost/snc_pat_tup.sn`)**: `(T1, T2, ...)` 튜플과 `.0`/`.1` 인덱싱, 구조 분해 `let (a, b) = ...`, OR-패턴 `A | B`, 범위 패턴 `1..=5`, 매치 가드 `if cond`, 중첩 패턴 및 엄격 `E83` 전수성 검증.
- **트레이트 기본 메서드 · 연산자 오버로딩 · `Display` · `Iterator` (`selfhost/snc_op_iter.sn`)**: `trait` 기본 구현, `Add`/`Sub`/`Mul`/`Div`/`Eq`/`Ord`/`Display`(`f"{obj}"`) 오버로딩, 무오버헤드 `Iterator`(`for x in iter` + `.map`/`.filter`/`.fold`/`.take`/`.sum`).
- **64-캡처 `FnMut` 클로저 & 1급 `String`/`str` (`selfhost/snc_clos_str.sn`)**: 최대 64개 가변(`FnMut`) 포함 클로저 캡처 및 `String` 메서드(`push`, `concat`, `slice`, `split`, `trim`, `contains`, `replace`, `len`).
- **통합 HIR & 멀티아키텍처 레이아웃 최적화 (`selfhost/snc_packed.sn`, `snc_ssa.sn`, `snc_arm64.sn`, `snc_wasm.sn`)**: 식 위치 `if`/`match` + 중첩 `f"..."`, `#[packed]` 구조체 및 `size_of`/`align_of`/`packed_size_of`, x64/ARM64/WASM 레이아웃 최적화.
- **0-Shell 병렬 CLI (`-j N`) & `b7` 함수 단위 증분 SMT 캐시 (`selfhost/snc_inc_par.sn`)**: Windows `CreateProcessW` 및 POSIX `fork+execvp` 네이티브 워커 풀(셸 호출 0회) + 결정론 `0..N-1` 출력 재생 + PID/ASLR 솔트 임시 경로, 함수 단위 SHA-256 증분 검증 캐시(`snc verify --incremental`).
- **SMT 2.0 · 네이티브 DWARF v5 / MSF 7.0 PDB · `snc lint` · 워크스페이스 LSP 3.0 (`snc_verify_smt.sn`, `snc_dwarf_pdb.sn`, `snc_fmt.sn`, `snc_lint.sn`, `snc_lsp.sn`)**: 128-간선 5-Hop 차분 그래프 + 옥타곤 합 제약(`x + y <= c`) + 2-Pass 자동 루프 불변식 추론 + 증명 기반 BCE; DWARF v5(`DW_TAG_structure_type`/`DW_OP_fbreg`) + MSF 7.0 PDB(`TPI`/`S_REGREL32`) + CodeView v2; `snc fmt` 최상위 `use` 정렬·중복 제거 & `snc lint`(`L01`–`L05`, `--fix`, `--json`, `--deny-warnings`); 워크스페이스 LSP 3.0(`signatureHelp`, `semanticTokens/full`, 64문서 형제 `use` 자동 색인, 실행 가능 `WorkspaceEdit` Quick Fix) — 전체 크기 **`2.18 MiB` (`2,289,152 B`)**, **`1,372 fns | smt=0`**, **10계층 엄격 보안 감사 10/10 통과**.

### ✨ 이전 마일스톤 (`v8.0.0 Final LTS`)
- **Track A — 최종 갭 완결**:
  - **바이너리 경량화 (v8.0 전 기능 추가 후에도 순감 `-251 KB`!)**: 선형 스캔 스필-슬롯 컬러링 + 호출자 크기/콜드패스 인라인 예산 제어로 `snc.exe`를 `2,179,072 B` → **`1,927,680 B` (`1.84 MiB`)**로, ARM64 바이너리를 **`-406 KB`** 감량 (`0` O3 폴백, 3-Stage SHA-256 고정점).
  - **ARM64·x64 SSA 비진입 블록 `let own` RAII 완성 (`E129` 완전 해소)**: 엔트리 블록 NULL 호이스팅 + 모든 CFG 탈출 경로(`return`/`break`/`continue`/블록 종료) NULL 가드 커스텀 `Drop`을 x64 · ARM64 Linux/macOS · VM(`--leak-fail` 누수 0건) 전 타깃에서 통일.
  - **0-Shell 네이티브 POSIX HTTPS (`std/https_posix.sn`)**: `proc_run("curl ...")` 및 `/tmp` 임시 파일을 완전 제거하고 순수 인메모리 `libcurl` + POSIX `fmemopen` FFI(`effects { ffi, mem }`), Fail-Closed TLS 1.2+ 및 HTTPS 전용 리다이렉트 고정을 구현.
  - **웹 WASM Playground `v8.0` 완전 대칭 (`458,608 B`, 외부 크레이트 0개)**: `E102`/`E103`/`E104`, `f"..."` 문자열 보간(`E82`/`E81` Secret/Tainted 차단), 일반화 `if let`/`while let`까지 브라우저에서 동일 실행.
- **Track B — 최종 핵심 4대 기능**:
  - **`f"..."` 문자열 보간 & 일반화 `if let` / `while let`**: 타입 인식 `{expr}`(`:s`/`:d`/`:x`/`:b`/`:f`/`:.N` + `{{`/`}}`), 0-누수 RAII, AOT/VM/WASM 전 타깃 `Secret<T>` `E82` 차단, 임의/제네릭 `Enum::Variant(...)` `if let`·`else if let`·`while let` 지원.
  - **제네릭 표준 컬렉션 (`Vec<T>`, `Map<K, V>`, `Option<T>`, `Result<T, E>`)**: 0-박싱 `slot_get::<T>`/`slot_set::<T>`, `impl Enum` 점 메서드 지원, 기존 `vec_*`/`map_*`/`opt_*`/`res_*` 100% 하위 호환 및 미사용 블로트 `0 B`.
  - **공식 코드 포매터 (`snc fmt` + LSP `textDocument/formatting`)**: 결정론적·멱등(`fmt(fmt(x)) == fmt(x)`), 주석·제네릭·수명 보존 Fail-Closed 포매터(`--check`, `--write`, `--stdout`) 및 VS Code / Open VSX (`Shift+Alt+F`) 연동.
  - **초경량 네이티브 컨테이너 (`std.container` + `snc box`)**: Docker 없이 동작하는 네이티브 격리 — Linux `fork`+`unshare`+`setrlimit`+`PR_SET_NO_NEW_PRIVS`+`seccomp-bpf`+`execve`(0-Shell), Windows `CreateJobObjectW`(`JOB_MEMORY`·`ACTIVE_PROCESS`·`PROCESS_TIME`·`KILL_ON_CLOSE`·원자적 타임아웃 강제종료), 전 OS 결정론 VM 샌드박스(`snc box run --vm`) + Fail-Closed `--strict-isolate`.

### ✨ 이전 주요 마일스톤 (`v7.0.0` Track C & `v6.4`)
- **`v7.0.0` Track C — 언어·표준 라이브러리·이중 검증 완결**: 다중 패스 제네릭 v2 + `where` 바운드(`E102`), 명시적 수명 `'a` outlives 검사(`E103`), 0-Leak 정적 태그 `dyn Trait`(`E104`), `std.regex`·`std.time`·`std.fs_ext`·`std.sqlite`·크로스플랫폼 오디오(WASAPI/CoreAudio/ALSA)·Linux Wayland/macOS Cocoa/`<svg>` GUI, 그리고 0-Dep Rust `sn-core`(352줄)와 `.snmir` v2 SHA-256으로 교차 검증하는 `dual_verify.py` CI를 완성했습니다.
- **`v6.4` — 4대 아키텍처 네이티브 셀프호스팅(Apple Silicon 실기 고정점 포함) & WASM/Debug 완성**: Windows x64 · Linux x64 · Linux ARM64 · macOS Apple Silicon 4타깃 자가 컴파일 고정점, WASM Import/`call_indirect`/WASI Preview 2 WIT 바인드젠, DWARF v5/PDB MSF 7.0/라이브 브레이크포인트 DAP 디버거를 완성했습니다.

### ✨ `v6.3` 주요 개편 사항 (아키텍처·보안 강화 — Frozen Island RO 가드 · VM 통합 검증 · 컨테이너 정보 흐름 · 대수적 이펙트 v2 · ARM64 PIE)
- **Frozen Island 읽기 전용 가드 & VM 통합 보안 파이프라인 (`selfhost/snc_own.sn`, `snc_vm.sn`, `std/island.sn`)**: `island_freeze` 이후 기존 포인터·별칭을 통한 변조(`mem_set_*`, `atomic_*`, `*p=`)를 정적 소유권 검사(`E91`)로 차단하고, `mem_freeze_ro`로 VM 청크를 `READONLY_FROZEN`으로 잠가 런타임 변조 시 `E_VM_READONLY_WRITE (115)`로 즉시 트랩합니다(AOT/WASM/ARM64에서는 0-비용 no-op). `vm_build_or_load_pol`이 `--vm`과 `--sandbox`에 동일한 엄격 SMT·`--forbid-unsafe`·`--require-unsafe-blocks`·`Secret`/`Tainted` 상수-시간 감사를 적용(정책 솔트 `.snb` 캐시)하며, FFI 반환 포인터 화이트리스트로 위조 정수 포인터 역참조를 차단(`E_VM_OOB 109`)합니다.
- **컨테이너 정보 흐름 추적 강화 (`selfhost/snc_lang_ext.sn`, `snc_self.sn`, `snc_vm.sn`)**: 구조체·배열·원시 버퍼(`mem_set_*` → `mem_get_*`)·클로저 캡처·`dll_call2..12` / `dll_call_f64_1..4` / `extern "C"` 및 WASM/ARM64 타깃을 경유하는 `Secret<T>`/`Tainted<T>` 세탁을 정적으로 차단합니다.
- **대수적 이펙트 v2 · ARM64 ELF64 `ET_DYN` PIE · `sn-sec` v6.3 (`snc_effects.sn`, `snc_arm64.sn`, `snc_island.sn`, `snc_dx.sn`, `tools/sn_sec/`)**: 대수적 이펙트를 16매개변수/8인자(`E98` 초과 검사)로 확장하고 상태 프레임의 `f64`/`Secret`/`Tainted` 타입 보존, 0-누수 1-shot 식 위치 `resume(k, v)`, `fiber_sched_free` 정리를 완성했습니다. Linux ARM64 출력을 ±4 GiB `ADRP+ADD`·동적 64KB 정렬 `.bss`·`impl` 메서드를 갖춘 **`ET_DYN` PIE**로 승격하고, `@fbip`(`E94`)·`defer` LIFO 소유권 검증·사용자 모듈 `--require-unsafe-blocks`를 강화했으며, `sn-sec`(`50.5 KiB`)에 ARM64 PIE 및 `.snb` 바이트코드 검증(`SN-SEC-304`/`SN-SEC-305`, 총 18규칙 SARIF 2.1.0)을 추가했습니다 — **전체 용량 `2,176,512 B <= 2,180,000 B` 라쳇 준수 · `1,067 fns | smt=0` · 3-Stage SHA-256 비트 동일**.

### ✨ `v6.2` 주요 개편 사항 (Blood × Rattle 최상위 3대 확장 — 재개 가능 대수적 이펙트 · `const fn` CTFE · `quick-specialize` · ARM64 NEON SLP · WASM SIMD128)
- **재개 가능한 1급 대수적 이펙트 (`selfhost/snc_effects.sn`, `std/effects.sn`, `E97`–`E99`)**: `effect` · `eff fn` · `perform E::op(...)` · `handle { ... } with { ... }` · 1-shot 무할당 `resume(k, val)` · 0-누수 `abort(val)` · 중첩 `eff fn` 투명 버블링 · 명시적 다중 재개 `resume_clone(k, val)` 백트래킹 · 무-FFI 협력적 파이버 스케줄러(`eff_step`/`eff_free`/`eff_clone`/`eff_arg`/`eff_result`)를 스택리스 상태 머신으로 구현 — x86-64·ARM64·WASM·`--vm`·`--sandbox --leak-fail` 전 타깃 호환, 정적 가드 `E97`(미처리 이펙트)·`E98`(`perform` 경계 차용)·`E99`(선형 `k` 이중 재개) 강제.
- **내장 `snc_vm` 기반 `const fn` CTFE & `quick-specialize` (`selfhost/snc_ctfe.sn`, `snc_vm.sn`, `E100`–`E101`)**: `effects { mem }` 능력 봉인 바이트코드 샌드박스(`max_steps=2M`, `max_mem=4MiB`, `E100` 비순수 / `E101` 트랩·한도 초과)에서 `const fn`, 스칼라 `const X = expr;`, `const TABLE: [i64|f64; N] = const_table(N, f);`를 컴파일 타임 평가해 8B 정렬 `.rodata` 및 WASM Data Section(ID 11)에 0-초기화로 직결합니다. `quick-specialize`는 `fn_addr(g)` 핫 고차 함수를 직접 호출(`F__qspec_<id>`, 모듈당 최대 32개)로 전문화해 SSA 인라인·자동 벡터화를 연쇄 발동하며 **`8.75×` 실측 가속**(`140ms → 16ms`)을 달성했습니다.
- **ARM64 NEON `f64x2` SLP & WASM `SIMD128 f64x2` 백엔드 대칭화 (`snc_arm64.sn`, `snc_wasm.sn`, `snc_simd.sn`, `snc_ssa.sn`)**: `ssa_pass_slp_f64` (`max_w=2`)를 ARM64 Linux/macOS에 직결(`FSQRT.2D`/`FMUL.2D`/`FDIV.2D` + 루프 우선 레지스터 할당 — `n-body` 실측 `5× FSQRT.2D/FMUL.2D/FDIV.2D` + `100× FMADD/FMSUB`), WASM Data Section(ID 11) 및 `SIMD128 f64x2`(`0xFD` `f64x2.add/sub/mul/div/sqrt`, Bun 실기 실행 검증), 전 타깃 대칭 `simd_f64x2_*`(x64 0-VEX SSE2/ARM64/WASM/VM)를 완성했습니다 — **전 기능 합산 `+21.0 KB`(`2,103,808 B <= 2,180,000 B`, 1M 토큰 버퍼, 3-Stage SHA-256 비트 동일, `fannkuch`/`n-body` 모두 Rust `-O3` 대비 15/15 전승)**.

### ✨ `v6.1` 주요 개편 사항 (Zero-Bloat 속도 혁신 — `fannkuch-redux`·`n-body` 모두 Rust `-O3` 추월)
- **최상단 파이프라이닝 2/4-wide `f64` SLP 벡터화 & 생애구간 분할 클로닝 (`snc_ssa_opt.sn`, `snc_autovec.sn`)**: 독립 `sqrt`/`div`/`x*sqrt(x)` 체인을 256-bit AVX1(`vsqrtpd`/`vmulpd`/`vdivpd`, 4-wide) 및 순수 0-VEX SSE2(`sqrtpd`/`mulpd`/`divpd`, 2-wide)로 동시 스케줄링하고, 다중사용 `FADD/FSUB` 생산자를 복제해 XMM 스필을 원천 제거했습니다.
- **다중 블록 SESE 소형 언롤 · 루프 필링 · 역방향 IV · 직선 XMM 복사 (`snc_ssa_opt.sn`, `snc_autovec.sn`)**: 소형 중첩 루프(`trip <= 8`) 언롤, 단일 선행 블록 병합, Dead Self-Store 제거, 핫 중첩 루프 1-회전 필링(`iv_init == 0`), 역방향 유도변수 강도절감(`hi_phi -= 1`), 정적 No-Alias 증명(`av_proven_noalias`) 기반 128-bit XMM 직선 복사(Pattern `7-fast`, CPUID/vzeroupper 0회)를 도입했습니다.
- **잔여 구간 선형 스캔 스필러 · XMM Remat 폴딩 & Zero-Bloat 압축 (`snc_regalloc.sn`, `snc_ssa.sn`, `snc_self.sn`)**: 잔여 구간 스필 휴리스틱(`max(li_end - cur_s, 1)`), XMM Rematerialization 메모리 오퍼랜드 폴딩, 핫-인식 인라이닝(`depth == 0: 24` / 루프 `96`), 단거리 역방향 `rel8` 분기 및 32비트 자동 0-확장 인코딩으로 **컴파일러 크기를 오히려 `-81.4 KB` 축소(`2,163,712 B → 2,082,304 B`)**하며 3-Stage SHA-256 고정점·`0` O3 폴백·`0` SSE2 VEX를 모두 달성했습니다.

### ✨ `v5.5.0` & `v5.4.0` 주요 개편 사항
- **AOT + VM 완전 일치 & 결정론 테스트 (`snc_vm.sn`, `snc_cli.sn`, `snc_tcb_kernel.sn`, `std/prop.sn`)**: `snc test --vm`에서 `fn prop_*` 속성 테스트 자동 스캔·축소(`prop_i64`/`prop_bytes`/`prop_cegar_hint`), `--seed`/`--cases`/`--replay`, 다중 파일 `.snc_cache/test_b5_<hash>.cache` 증분 캐시, `--mock-time <ms>` 결정론 시계 브리지, `--emit-verdict` JSON 구체 반례 `smtWitness`를 지원합니다.
- **RAII `provide` 모킹 · 구조적 `scope` · `#[derive(Json, Cli, SqlRow)]`**: 전역 상태 없는 `MemFs`/`MockClockAt`/`HttpLoopback`(GET/POST·라이브 훅) 모킹, `async fn` 내부 논블로킹 `race`/`timeout` `.await` 전개, 조기 `return` 안전 RAII `scope sc { ... }`, `rt_tick`, `i64`/`f64`/`bool`/`str` 4종 필드 선언적 `#[derive]`를 제공합니다.
- **8종 통일 대수 · OCP MX SNN · STDP 스트림 & SEC-01..09 하드닝**: `std.algebra`(`DualQ16`/`IvQ16`/`GF(2^8)` 포함 8종 완성), `std.snn_stream`(16 ns/샘플 드리프트 이상 탐지 + 바이너리/텍스트 인과 규칙 영속화), SNN v5.0 / MDW v2 + RFC 8032 Ed25519, Fail-Closed 설치 스크립트 체크섬 검증 (`941 fns | smt=0 | 2.01 MB`).

### ✨ `v5.3.1` & `v5.3.0` 주요 개편 사항
- **프로덕션 바이트코드 VM 인터프리터 & `#[cfg(vm|aot)]` (`snc_vm.sn`, `snc_cfg.sn`, `snc_dap.sn`)**: 일반 `--vm`을 스텝 무제한 · 512 MB 기본 힙 · O(1) 해시 슬롯 재활용/동적 확장(최대 100만 객체) · O(1) 꼬리 호출(`OP_TAIL_CALL`) · 캡처 클로저(`OP_CALL_CLOSURE`) · 태그드 `fn_addr` · `extern "C"` FFI · SIMD 직결 · `.snb` 캐시 및 `#[cfg(vm|aot|engine)]` 분기까지 갖춘 프로덕션 엔진으로 개편 — VM 호환 테스트 **49 / 49 (100%)**, 5-모드 차등 퍼저 **500 / 500** 통과.
- **OWN-ISLAND 5계층 하이브리드 메모리 (`std/island.sn`, `snc_island.sn`, `E90`–`E95`)**: Static FBIP(`@fbip`), SSA 인라인 범프 Owned Island, 0바이트 헤더 Side-Bitmap Micro-GC & 이종 도메인(`effects { gc }`), 락프리 제로-카피 Frozen Island(`freeze()`).
- **Pure-VEX · FMA3 · `--cpu sse2` & 8개 언어 벤치마크**: `n-body` `211.9 ms`(`2.00×` 가속, `6.5 KB` PE32+ 출력), `--cpu sse2` 무-VEX 감사(`0 VEX`) + Dekker 무오차 FMA 폴백, 48kHz 무할당 SNN 오디오 DSP(`< 50 µs/블록`), 12모듈 Zero-WebView HTML/CSS UI + `packages/synapse-dsp-ui`.
- **설치 스크립트 SHA-256 검증 & 공식 웹사이트 런칭**: `install.ps1`(SSE2 자동 폴백 포함)·`install.sh`에 `SHA256SUMS.txt` 자동 무결성 검증 추가, Scoop/WinGet/npm/VS Code 문법 최신화, 공식 언어 웹사이트 & 24편 한/영 문서 포털([**sn.minseok.online**](https://sn.minseok.online)) 오픈.

### ✨ `v5.2.0` 주요 개편 사항
- **ARM64 ISA · SSA 1024 로컬 · `let own` 건전성 (`snc_arm64.sn`, `snc_ssa.sn`)**: 대형 프레임(`>= 4KB`) 및 오프셋(`>= 32760`)에서 `SP(31)`가 `XZR`로 디코딩되던 버그를 확장 레지스터 `ADD/SUB UXTX`로 수정, 미구현 OpCode(`SXTW`, `f32<->f64`, `mem_get/set_f32`) 완성, SSA 로컬 테이블 `256 → 1024` 확장(ARM64 320-로컬 `qemu-aarch64` 실기 통과), 커스텀 `Drop` 구조체·재대입·비진입 블록 `let own` 안전 폴백 적용.
- **전처리기·SourceMap 무결성 (`snc_traits.sn`, `snc_cfg.sn`, `snc_macro.sn`, `snc_generics.sn`)**: `tr_skip_balanced` 및 5개 전처리기 전체에 문자 리터럴(`'"'`, `'}'`) 및 블록 주석(`/* ... */`) 처리 적용, 합성 코드 8MB 한도 통일 및 `// @sn_file <generated:...>` 분리.
- **`async fn` v2 · 크로스플랫폼 `std/` (`snc_async.sn`, `std/async_io.sn`, `std/sync.sn`, `std/async_rt.sn`, `std/thread.sn`, `std/json.sn`)**: 128 스텝/로컬(초과 시 명시적 에러), `else if` 체인, `while` `break`/`continue`, 원본 `effects` 및 줄 번호 보존, `E87` 밑줄/`borrow()` 감지; `std/async_io.sn` 크로스플랫폼화(`WSAPoll`/POSIX `poll`/static 폴백), Linux GNU `usleep`/`sched_yield`/`pthread_self` 직결, `std.sync`↔`std.thread`(`os_mutex_*`) 심볼 충돌 해소, `json_b_i64(i64::MIN)` 및 제어문자 이스케이프 수정.
- **증분 캐시 `b4:` · CLI · 멀티파일 LSP (`snc_cli.sn`, `snc_lsp.sn`)**: 의존 모듈 함수 본문 수정 시 스테일 바이너리가 나오지 않도록 `--incremental`을 전량 바이트 SHA-256 + 전 플래그/아이콘 해시(`b4:`)로 개편, `snc test` `#[cfg]` 선행 평가 및 상대 경로 보존, 크로스플랫폼 `snc bootstrap`·`snc init .` 수정, LSP 임포트 모듈 실제 `file:///` URI `Go to Definition` 및 호스트 타깃 자동 반영.

### ✨ `v5.1.1` 주요 패치 사항
- **ARM64 백엔드 건전성 수정 (`selfhost/snc_arm64.sn`)**: `OP_SELECT(32)` 피연산자·인코딩 역전 수정(`CMP X11(cond), XZR; CSEL X9, X9(tv), X10(fv), NE` = `0x9A8A1129`, ARM64 `f64` 중첩 `else if` 버그 해결), `BR(61)` 크리티컬 엣지 PHI 트램펄린(`a64_has_edge_phis`/`a64_emit_edge_phis`) 추가, `FCMP(31)` `<`/`<=` IEEE-754 NaN 안전 조건 코드(`MI(4)`/`LS(9)`) 적용. CI `qemu-aarch64`에서 `v5_1_arm64_test.sn` 및 `v4_1_0_hardening_ed25519_test.sn` 실기 실행 검증.

### ✨ `v5.1.0` 주요 개편 사항
- **P0 멀티파일 SourceMap · `#[cfg]` 복합 조건 · 크로스플랫폼 통합 `std/`**: 임포트 모듈 오류의 정확한 `file:line:col` + 캐럿 진단(LSP 안전 매핑 포함) 및 8MB 전처리 버퍼; `#[cfg(all/any/not/target_env)]` 및 `b3:` 타깃 인식 증분 캐시; `std/sync`·`env`·`thread`·`net`·`async_rt`(상태 비트 규약 기반 취소 안전 재귀 `fut_free`) 크로스플랫폼 통합; Linux x86-64 `rt_alloc` REX 수정, `dll_call0..4` 간접 호출 및 ELF `0755` 자동 권한 부여.
- **P1 SSA-O3/ARM64 `enum`/`match`/`let own` · 일반화 `async fn` · Linux 네이티브 셀프호스팅**: `enum`/`match`(`E83` 전수 검사)·안전 `let own` 자동 해제를 SSA-O3로 승격 + ARM64 `LOAD_OFF`/`STORE_OFF`; 임의 중첩 `while`/`if`/`else`·다중 `.await`·조기 `return`·`pub async fn` 지원 및 `.await` 경계 차용 차단(`E87` `SN-ASYNC-001`); **Linux x86-64 네이티브 `snc-linux-x86_64` 자가 컴파일 고정점(Windows 크로스 빌드와 비트 100% 일치)**.
- **P2 1024 로컬 슬롯 & Windows 4KB 스택 프로브 · VM v4 `CMP_JZ` · 3-Hop SMT**: 컴파일러·VM 로컬 한도 `256 → 1024` 확장 + Windows `>= 4KB` 프레임 4KB `__chkstk` 프로브(4KB 미만 오버헤드 0); `.snb` v4 동일 라인 `BLT_LOC_LOC_JZ`/`BLE_LOC_LOC_JZ` 슈퍼인스트럭션; 3-hop Bellman-Ford SMT 추이 폐포 + 오버플로우/음수 사이클 가드.
- **P3 CI·VS Code 확장 `5.1.0`·듀얼 플랫폼 배포**: CI에 Linux 네이티브 자가 컴파일 비트 동치 검증 및 `diff_fuzz --cases 50` 추가, 레거시 `editors/vscode/` 제거, `editors/vscode-synapse/` `5.1.0`(`--trace`/`--hardened` 명령 및 스니펫 4종 추가), Windows(`snc.exe`) + Linux(`snc-linux-x86_64`) 듀얼 릴리즈 배포.

### ✨ `v5.0.0` 핵심 기반 사항
- **P0 메모리·표준 라이브러리 개편**: Linux x86-64 / ARM64 7-사이즈 클래스 O(1) Slab+FreeList 할당기(원자적 스핀락 + 재사용 0-초기화), WASM 전체 Free-List 순회(64KB 단일 페이지 30,000회 할당/해제), REPL/RPC `ctx_reset(c)` 무누수 재사용, 64비트 SplitMix64 인터리브드 `std/map.sn` + `try_get`/`try_pop` + 벌크 `std/str.sn` + 유휴 백오프 `std/async_rt.sn`.
- **P1 SMT·VM·프로파일러**: Sparse Difference-Graph SMT(`x - y <= c`, 1-hop 추이적 엄격 부등호 `ensures { result < n }` 증명), 점프 안전 VM 슈퍼인스트럭션(`ADD_LOC_IMM`/`ADD_LOC_LOC`) + Sentinel `HALT`, 0-Dep `--trace <file.json>` Perfetto 호환 프로파일러, `std/handle.sn`(64비트 `GenHandle` & No-OOM `SlotPool`), IEEE 754-2008 정밀 `f64_min/max_precise`.
- **P2 언어·SSA 코어**: `#[cfg(target_os/target_arch/not(...))]` 조건부 컴파일, `while cond { let v = expr.await; ... }` 루프 `.await` 상태 머신, SSA-O3 배열 리터럴/인덱싱(`arr[i]`) 네이티브 지원 및 AVX2 자동 벡터화 `hdr_bb` 불변성 버그 수정.
- **P3 멀티코어·하드닝·진단**: `std/ring.sn`(128B `CachePadded` Vyukov Lock-Free MPMC `BoundedRing` + 비재귀 배압 `ring_push_or_help`), 옵트인 `--hardened`/`--fuel <N>` 루프 연료 트랩(`ud2`), Rustc 스타일 거터 라인 번호 & `^^^` 캐럿 스팬 진단.

---

## 📊 8개 언어 · VM 정면 실측 벤치마크

동일 Windows x86-64 머신 실측 (5회 중앙값, 8개 언어 출력 체크섬 비트 100% 일치):

### 1. Benchmarks Game — 8개 언어 정면 비교 (`--release`)

| 언어 / 런타임 | `binary-trees` (N=18) | `fannkuch-redux` (N=10) | `n-body` (5M steps) | 바이너리 크기 | 빌드 시간 |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Synapse (`snc --release`, v6.1)** | **282.3 ms** (2위 · OWN-ISLAND) | **147.7 ms** (1위 · 최소 138.5 ms) | **170.5 ms** (1위 · 최소 160.7 ms) | **5.6 – 8.7 KB** | **0 – 16 ms** |
| Rust (`rustc -C opt-level=3`) | 334.8 ms (3위 · Arena) | 157.7 ms (2위 · 최소 146.9 ms) | 182.5 ms (2위 · 최소 174.5 ms) | 133 – 137 KB | 226 – 430 ms |
| C (`gcc -O3 -march=native`) | 130.6 ms (1위 · Arena) | 180.4 ms (4위) | 211.7 ms (3위 · 최소 203.7 ms) | 64 – 67 KB | 245 – 314 ms |
| Go `1.25` | 1,872.7 ms (7위 · GC) | 175.6 ms (3위) | 298.5 ms (4위) | 2,288 KB | 526 – 610 ms |
| Java `21` (HotSpot JIT) | 519.9 ms (4위) | 400.1 ms (7위) | 388.3 ms (5위) | JIT | — |
| Bun `1.4` (JSC JIT) | 575.8 ms (5위) | 267.9 ms (5위) | 446.5 ms (6위) | JIT | — |
| Node.js `24` (V8 JIT) | 812.7 ms (6위) | 269.3 ms (6위) | 669.1 ms (7위) | JIT | — |
| Python `3.14` (CPython) | 9,769.8 ms (8위) | 10,157.3 ms (8위) | 48,061.5 ms (8위) | 인터프리터 | — |

> 출력 체크섬(8개 언어 비트 일치): `binary-trees` `1048575 | 66759344 | 524287`, `fannkuch-redux` `73196 | 38`, `n-body` `-169075163 | -169083133`.  
> `fannkuch-redux` 및 `n-body`의 Rust `-O3` / GCC `-O3 -march=native` 비교는 Windows x86-64(Ryzen 7 9700X) **15라운드 ABBA 인터리브 실측(항목당 30샘플)** 결과입니다. Synapse는 100% 범용 컴파일러 패스만으로 `fannkuch-redux`(**Rust 대비 `-9.92 ms` / `+6.29%` 빠름, 14/15승, `23.5×` 작음**), `n-body`(**Rust 대비 `-12.00 ms` / `+6.58%` 빠름, 13/15승, `15.8×` 작음** · **GCC `-O3 -march=native` 대비 `-45.56 ms` / `+21.52%` 빠름, 10/10 전승**), `binary-trees`(**Rust 아레나 대비 `1.19×` 빠름, `16×` 작음**)를 모두 추월하며 `0` O3 TV 폴백과 `--cpu sse2` 0-VEX 비트-정확 폴백을 유지합니다.

### 2. 프로덕션 바이트코드 VM (`--vm`) vs CPython · JIT 비교

동일 4종 커널(`2M 루프 + 500K 배열 R/W + fib(25) + 500K 꼬리합`, 체크섬 `1999999000000 / 374999750000 / 75025 / 125000250000` 비트 일치):

| 엔진 | 중앙값 | 최솟값 | 비고 |
| :--- | :---: | :---: | :--- |
| **Synapse AOT (`--release`)** | **19.0 ms** | 18.7 ms | 네이티브 PE32+ (`5.5 KB`) |
| Node.js `24` (V8 JIT) | 28.5 ms | — | JIT 컴파일 |
| Bun `1.4` (JSC JIT) | 47.5 ms | — | JIT 컴파일 |
| **Synapse 프로덕션 VM (`--vm`)** | **186.8 ms** | **184.5 ms** | **0-JIT 바이트코드 VM + 슈퍼명령어 + MRU 가드 (CPython 3.14 대비 `1.63×` 빠름)** |
| Python `3.14` (CPython) | 304.8 ms | 299.1 ms | C 작성 바이트코드 인터프리터 |

### 3. 컴파일러 크기·속도 및 `rustc -C opt-level=3` 마이크로 벤치마크

| 워크로드 | **Synapse (`snc --release`)** | Rust (`rustc -C opt-level=3`) | 비고 |
| :--- | :---: | :---: | :--- |
| **`bench_tight_loop(200M)`** | **15.5 ms** (AVX2 8-lane 자동 벡터화) | 30.3 ms | **2.0× 빠름** |
| **`fib(38)`** | **93.0 ms** (2단계 리프 인라이닝) | 92.9 ms | **동급 (1.00×)** |
| **`bench_cgo_loop(100M, 7)`** | **94.0 ms** (레지스터 상주 매직 승수) | 118.8 ms | **1.26× 빠름** |
| **자가 컴파일 (`snc_self.sn --release`)** | **610 – 656 ms** (`2,082,304 B` / `1.99 MiB`) | — | **Stage2 == Stage3 SHA-256 고정점 · `1,000 fns`, `0` TV 폴백** |
| **SNN (`16→16→4, T=8`, 1만회)** | **94 ms** (`9.4 µs`/추론, **초당 10.6만회**) | — | **48kHz 오디오 콜백 무할당** |

---

## 🎯 지원 빌드 타깃 (8종)

```powershell
# Windows x86-64 PE32+ 실행 파일 / DLL
snc build app.sn --release -o app.exe
snc build core.sn --dll -o core.dll

# Linux x86-64 정적 PIE / 동적 ELF64 / 공유 라이브러리(.so) (Oracle Linux 9 실기 검증)
snc build app.sn --target elf64 --release -o app_linux
snc build app.sn --target elf64-dyn -o app_linux_dyn
snc build lib.sn --target elf64-so -o libcore.so

# Linux AArch64 정적 ELF64 + NEON 128-bit (`i64`/`f64`) + 파일/표준출력 풀런타임 syscall (Docker linux/arm64 실기 검증)
snc build app.sn --target arm64-linux -o app_arm64

# macOS Apple Silicon ARM64 Mach-O 64 (LC_UUID + LC_BUILD_VERSION + Ad-Hoc SHA-256 코드서명)
snc build app.sn --target arm64-macos -o app_macos

# WebAssembly 1.0 + SIMD128 (.wasm) 및 바이트코드 (.snb)
snc build mod.sn --target wasm --wit -o mod.wasm
snc build app.sn --target bytecode -o app.snb
```

---

## 💻 주요 CLI 명령어

| 명령어 | 설명 |
| :--- | :--- |
| `snc build <in.sn> [--release] [--incremental] [--lto] [--trace <f.json>] [--hardened] [--fuel <N>] [--icon <f.ico>] [--target <t>] [--debug] [-j N] [-o <out>]` | `b6:`/`b7:` SHA-256 증분 캐시, DWARF v5 / MSF 7.0 PDB / CodeView v2 디버그 정보, 8종 타깃 네이티브/WASM/바이트코드 빌드 |
| `snc verify <in.sn> [--strict] [--forbid-unsafe] [--incremental]` | Micro-TCB 정적 증명(SMT 2.0 옥타곤 + 자동 루프 불변식, `b7` 함수 단위 캐시, 소유권 v2, 효과 격리, `unsafe` 금지) |
| `snc check <in.sn...> [--strict] [--json] [-j N]` | 0-Shell 병렬 증분 타입·효과·소유권 검사 + AI Fix-It JSON 출력 |
| `snc lint <in.sn...> [--fix] [--json] [--deny-warnings]` | 공식 정적 린터(`L01`–`L05`: 미사용 변수, 불필요한 `mut`, 도달 불가 코드, 중복 `use`, 빈 블록) 및 Fail-Closed `--fix` |
| `snc fmt <in.sn...> [--check] [--write] [--stdout]` | 최상위 `use` 정렬·중복 제거 포함 결정론·멱등 코드 포매터 |
| `snc box <check\|run> [file.sn] [--vm] [--mem N] [--cpu N] [--strict-isolate]` | 초경량 네이티브 컨테이너 격리(Linux 네임스페이스/seccomp-bpf, Windows Job Object, 크로스 OS VM 샌드박스) |
| `snc run` / `snc test [-j N]` / `snc eval` / `snc repl` / `snc vm-rpc` | 네이티브·병렬(`-j N`) 및 세대-태그 힙 가드 VM(`--vm --sandbox --leak-fail`) 즉시 실행 |
| `snc pkg <search\|publish\|install\|lock\|verify\|resolve\|keygen\|sign-pk\|verify-pk>` | 중앙 레지스트리 검색·게시·설치 + **0-Dep RFC 8032 Ed25519** 서명·변조 검증 (`bun run registry/server.ts` 연동) |
| `snc lsp` | 0-Dep **LSP 3.0** 서버 (진단, 호버, 정의, 형제 `use` 자동 색인 크로스-파일 `references`/`rename`, `signatureHelp`, `semanticTokens/full`, `inlayHint`, 실행 가능 `WorkspaceEdit` Quick Fix, `formatting`) |
| `snc dap` | `snc_vm` **실시간 브레이크포인트 정지·라인 스텝(`next`/`stepIn`/`continue`)·라이브 지역변수 값 조회·`evaluate`** DAP 디버거 |
| `snc cimport` / `rsimport` / `cppimport` / `bindgen` | C / Rust / C++ / Tauri v2 자동 바인딩 생성기 |
| `snc evolve` / `snc snn` / `snc bootstrap` | 시계열 자가진화 원장, Q16.16 SNN v2.0 (양방향 STDP·불응기·적응임계치·1024 해시·PGO 연동), 3단계 고정점 부트스트랩 |

---

## 📦 중앙 패키지 레지스트리 및 에디터 확장 (v4.6.0)

- **VS Code 확장 (`editors/vscode-synapse/`)**: npm 의존성 0%, `bun build` 번들링 + 공식 `.vsix` 패키징(`synapse-snc-4.6.0.vsix`). `snc lsp`·`snc dap` 자동 연결, 구문 강조, 스니펫, 빠른 검증/실행 커맨드 제공.
- **중앙 패키지 레지스트리 (`registry/server.ts`, `registry/index.jsonl`)**: 0-Dep Bun 네이티브 HTTP 서버(`bun run registry/server.ts`)와 `snc pkg search / publish / install` 클라이언트 내장. SemVer 버전 해결 및 SHA-256 + RFC 8032 Ed25519 서명 변조 즉시 차단.
- **컴파일러 모듈화**: `selfhost/snc_runtime_x64.sn`(925줄)·`selfhost/snc_cli.sn`(955줄) 분리로 `selfhost/snc_self.sn`을 `4,703`줄(-28.4%)로 경량화하고 3단계 고정점(`fns=798`, `smt=0`) 유지.

---

## 🔄 3단계 셀프호스팅 고정점 부트스트랩

```powershell
.\bin\snc.exe build selfhost\snc_self.sn --release -o build\snc1.exe
.\build\snc1.exe build selfhost\snc_self.sn --release -o build\snc2.exe
.\build\snc2.exe build selfhost\snc_self.sn --release -o build\snc3.exe
# 비트 완전 동일 고정점 검증:
(Get-FileHash build\snc2.exe).Hash -eq (Get-FileHash build\snc3.exe).Hash
# 엄격 Micro-TCB 자가 감사:
.\build\snc3.exe verify selfhost\snc_self.sn --strict --forbid-unsafe
```
