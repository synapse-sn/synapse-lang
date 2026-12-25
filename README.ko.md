# ⚡ Synapse Lang (`snc`) v5.0.0

> **100% 순수 `.sn` 셀프호스팅 최적화 컴파일러 (`7-Class Slab+FreeList` · `SSA-O3 배열` · `Sparse Diff-Graph SMT` · `VM 슈퍼인스트럭션` · `--trace` Perfetto JSON · `#[cfg]` · `루프 .await` · `No-OOM GenHandle` · `128B CachePadded MPMC Ring` · `--hardened` 연료 트랩) — Cargo / Rust / LLVM / MSVC 의존성 0%**  
> 🌐 **언어 / Language**: **한국어 (Korean)** | [English (Global)](./README.md)  
> **최신 릴리즈**: [v5.0.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v5.0.0) | **VS Code Marketplace**: [`synapse-sn.synapse-snc`](https://marketplace.visualstudio.com/items?itemName=synapse-sn.synapse-snc) | **Open VSX**: [`synapse-sn.synapse-lang`](https://open-vsx.org/extension/synapse-sn/synapse-lang) | **언어 명세**: [SPEC.md](./SPEC.md)

> [!NOTE]
> **동명 프로젝트 구분 안내:** 이 저장소(`synapse-sn/synapse-lang`, 컴파일러 `snc`, 파일 확장자 `.sn`)는 외부 의존성 없이 자체 컴파일되는 독립 시스템 프로그래밍 언어입니다. Microsoft Azure Synapse Analytics나 동명의 다른 양자/DSL 언어("Synapse-Lang"), 그리고 `xzdes.synapse-lang` · `synapse-lang.synapse-language` 등 타 마켓플레이스 확장과는 완전히 별개의 프로젝트입니다.

`Synapse Lang`은 **제로 라이프타임 메모리 소유권 v2**(`let own`, RAII Auto-Drop, 필드 분리 차용, O(1) `region` 범프 아레나), 1급 **효과·계약(`requires`/`ensures`/`effects`)**, **SSA-O3 + 계약 기반 최적화(CGO)**, **0-Dep RFC 8032 Ed25519 전자서명**을 단일 컴파일러에 통합한 시스템 프로그래밍 언어입니다.  
단일 `snc.exe` 바이너리로 **Windows x86-64 PE32+(`.exe`/`.dll`)**, **Linux x86-64 ELF64(정적 PIE / 동적 `.so`)**, **Linux AArch64 ELF64 + NEON**, **macOS Apple Silicon Mach-O 64(`LC_UUID`/`LC_BUILD_VERSION`/Ad-Hoc SHA-256)**, **WebAssembly 1.0 + SIMD128(`.wasm`)**, **`.snb` 바이트코드**를 외부 툴체인 없이 직접 생성합니다.

---

## 🚀 빠른 시작

### 1. 1줄 자동 설치 · 패키지 매니저 · 공식 에디터 확장

**방법 A — Windows 1줄 공식 설치 (권장: `snc.exe` 다운로드 + `PATH` 등록 + `.sn`/`.snb` 탐색기 아이콘 자동 연결, 관리자 권한 불필요):**
```powershell
irm https://synapse.minseok.online/install.ps1 | iex
```

**방법 B — 패키지 매니저 (Scoop / WinGet):**
```powershell
# Scoop 1줄 설치 (PATH 및 .sn/.snb 아이콘 자동 등록)
scoop install https://synapse.minseok.online/scoop.json
# 또는 공식 Scoop 버킷 추가 후 설치:
scoop bucket add synapse https://github.com/synapse-sn/synapse-lang
scoop install synapse

# WinGet (검증된 v1.6.0 매니페스트: packaging/winget/manifests/s/SynapseSN/SynapseLang/5.0.0)
winget validate --manifest .\packaging\winget\manifests\s\SynapseSN\SynapseLang\5.0.0
```

**방법 C — 단일 바이너리 수동 다운로드 및 공식 에디터 확장:**
[v5.0.0 릴리즈](https://github.com/synapse-sn/synapse-lang/releases/tag/v5.0.0)에서 `snc.exe` (`1,958,912 B`, `--release --icon assets\synapse.ico` SSA-O3 3-Stage 고정점)를 내려받아 `bin/snc.exe`(또는 `PATH`)에 배치하면 즉시 사용할 수 있습니다.

```powershell
# SHA-256 무결성 검증 (v5.0.0 --release --icon 3-Stage 고정점)
Get-FileHash .\bin\snc.exe -Algorithm SHA256
# 기대값: 13B239F73E0E6BBE5935DF45078C4F7AE823CC7AE4C7669473081791DBBC1033

# VS Code 공식 마켓플레이스에서 설치
code --install-extension synapse-sn.synapse-snc

# Open VSX (Cursor / Windsurf / VSCodium): synapse-sn.synapse-lang
# 또는 오프라인 .vsix 수동 설치:
code --install-extension synapse-snc-4.6.0.vsix
```

### 2. 프로젝트 생성 · 엄격 검증 · 빌드 및 실행
```powershell
.\bin\snc.exe init my_app
cd my_app

# 엄격 Micro-TCB 검증 (unsafe 0건, SMT 계약 + 소유권 v2 + 효과 격리)
..\bin\snc.exe verify src\main.sn --strict --forbid-unsafe

# 바이트코드 VM 즉시 실행 (슈퍼인스트럭션 융합) 또는 Perfetto 트레이스 포함 네이티브 릴리즈 빌드
..\bin\snc.exe run src\main.sn --vm --sandbox --leak-fail
..\bin\snc.exe build src\main.sn --release --incremental --trace build_trace.json -o out\my_app.exe

# 옵트인 --hardened 빌드 (비신뢰 코드 무한루프 결정론적 연료 트랩 주입; 기본 빌드 오버헤드 0)
..\bin\snc.exe build src\main.sn --hardened --fuel 10000000 -o out\my_app_hardened.exe
```

### ✨ `v5.0.0` 주요 개편 사항
- **P0 메모리·표준 라이브러리 개편**: Linux x86-64 / ARM64 7-사이즈 클래스 O(1) Slab+FreeList 할당기(원자적 스핀락 + 재사용 0-초기화), WASM 전체 Free-List 순회(64KB 단일 페이지 30,000회 할당/해제), REPL/RPC `ctx_reset(c)` 무누수 재사용, 64비트 SplitMix64 인터리브드 `std/map.sn` + `try_get`/`try_pop` + 벌크 `std/str.sn` + 유휴 백오프 `std/async_rt.sn`.
- **P1 SMT·VM·프로파일러**: Sparse Difference-Graph SMT(`x - y <= c`, 1-hop 추이적 엄격 부등호 `ensures { result < n }` 증명), 점프 안전 VM 슈퍼인스트럭션(`ADD_LOC_IMM`/`ADD_LOC_LOC`) + Sentinel `HALT`, 0-Dep `--trace <file.json>` Perfetto 호환 프로파일러, `std/handle.sn`(64비트 `GenHandle` & No-OOM `SlotPool`), IEEE 754-2008 정밀 `f64_min/max_precise`.
- **P2 언어·SSA 코어**: `#[cfg(target_os/target_arch/not(...))]` 조건부 컴파일, `while cond { let v = expr.await; ... }` 루프 `.await` 상태 머신, SSA-O3 배열 리터럴/인덱싱(`arr[i]`) 네이티브 지원 및 AVX2 자동 벡터화 `hdr_bb` 불변성 버그 수정.
- **P3 멀티코어·하드닝·진단**: `std/ring.sn`(128B `CachePadded` Vyukov Lock-Free MPMC `BoundedRing` + 비재귀 배압 `ring_push_or_help`), 옵트인 `--hardened`/`--fuel <N>` 루프 연료 트랩(`ud2`), Rustc 스타일 거터 라인 번호 & `^^^` 캐럿 스팬 진단.

---

## 📊 `rustc -C opt-level=3` 정면 실측 벤치마크

동일 Windows x86-64 머신에서 [`examples/bench_vs_rust.sn`](./examples/bench_vs_rust.sn) 실행 (4개 종목 체크섬 100% 비트 일치):

| 워크로드 | Synapse `v4.3.0` | **Synapse `v4.5.0` (`--release`)** | Rust (`rustc -C opt-level=3`) | 결과 |
| :--- | :---: | :---: | :---: | :---: |
| **`bench_tight_loop(200M)`** | 15 – 16 ms | **15 – 16 ms** (AVX2 8-lane) | 30.3 ms | **2.0× 빠름** |
| **`fib(38)`** | 93 – 94 ms | **93 – 94 ms** (2단계 리프 인라이닝) | 92.9 – 93.3 ms | **동급 (1.00×)** |
| **`bench_cgo_loop(100M, 7)`** | 94 – 109 ms | **94 – 109 ms** (레지스터 상주 매직 승수) | 118.8 – 121.5 ms | **1.26× 빠름** |
| **`tail_sum(100M)`** | 0 ms | **0 ms** (SCEV / TCO) | 0.0 ms | **동급** |
| **종합 (3회 중 최속)** | 203 ms | **203 ms** | 242.3 ms | **종합 1.19× 우세** |
| **자가 컴파일 (`snc_self.sn`)** | 5,173 ms (`2.09 MB`) | **5,407 ms (`1.84 MB`, -11.9% 축소)** | — | **SSA-O3 `OP_STR` + 8K 테이블** |
| **SNN v2.0 (`16→16→4, T=8`, 1만회)** | 110 ms | **94 ms** (`9.4 µs`/추론, **초당 10.6만회!**) | — | **4-way 언롤 + AVX2 복사/초기화** |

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
| `snc build <in.sn> [--release] [--incremental] [--lto] [--icon <f.ico>] [--target <t>] [-o <out>]` | 듀얼해시 `b2:` Opaque 증분 캐시, PE32+ `.rsrc` 아이콘 임베드 및 8종 타깃 네이티브/WASM/바이트코드 빌드 |
| `snc verify <in.sn> [--strict] [--forbid-unsafe]` | Micro-TCB 정적 증명(SMT 관계형 계약, 소유권 v2, 효과 격리, `unsafe` 금지) |
| `snc check <in.sn> [--strict] [--json]` | 고속 증분 타입·효과·소유권 검사 + AI Fix-It JSON 출력 |
| `snc run` / `snc test` / `snc eval` / `snc repl` / `snc vm-rpc` | 네이티브 및 세대-태그 힙 가드 VM(`--vm --sandbox --leak-fail`) 즉시 실행 |
| `snc pkg <search\|publish\|install\|lock\|verify\|resolve\|keygen\|sign-pk\|verify-pk>` | 중앙 레지스트리 검색·게시·설치 + **0-Dep RFC 8032 Ed25519** 서명·변조 검증 (`bun run registry/server.ts` 연동) |
| `snc lsp` | 0-Dep **LSP 3.0** 서버 (진단, 호버, 정의, **워크스페이스 크로스-파일 `references`/`rename`**, **타입 추론 `inlayHint`**, **진단 연동 `codeAction`**) |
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
