# ⚡ Synapse Lang (`snc`) v5.2.0

> **100% Pure `.sn` Cross-OS Self-Hosting Optimizing Compiler (`ARM64 Extended-SP & Full SSA Ops` + `SSA 1024 Locals & Drop-Safe Own` + `Async v2 (else-if/break/continue/128-step)` + `b4: Full-Content Incremental Cache` + `Cross-Platform std/async_io & POSIX poll/usleep` + `Multi-File LSP Definition`) — 0% Cargo / Rust / LLVM / MSVC Dependency**  
> 🌐 **Language / 언어**: **English (Global)** | [한국어 (Korean)](./README.ko.md)  
> **Latest Release**: [v5.2.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v5.2.0) | **VS Code Marketplace**: [`synapse-sn.synapse-snc`](https://marketplace.visualstudio.com/items?itemName=synapse-sn.synapse-snc) | **Open VSX**: [`synapse-sn.synapse-lang`](https://open-vsx.org/extension/synapse-sn/synapse-lang) | **Spec**: [SPEC.md](./SPEC.md)

> [!NOTE]
> **Disambiguation:** This repository (`synapse-sn/synapse-lang`, compiler `snc`, file extension `.sn`) is an independent, zero-dependency, self-hosting systems programming language. It is **not affiliated with** Microsoft Azure Synapse Analytics, unrelated quantum/DSL projects named "Synapse-Lang", or other marketplace extensions such as `xzdes.synapse-lang` or `synapse-lang.synapse-language`.

`Synapse Lang` is a zero-dependency, self-hosting systems programming language that combines **Zero-Lifetime Ownership v2** (`let own`, RAII Auto-Drop, Field Split-Borrow, O(1) `region` Bump Arena), first-class **Effects & Contracts (`requires`/`ensures`/`effects`)**, **SSA-O3 + Contract-Guided Optimization (CGO)**, and **cryptographic supply-chain signing (0-Dep RFC 8032 Ed25519)**.  
A single `snc.exe` binary compiles directly to **Windows x86-64 PE32+ (`.exe`/`.dll`)**, **Linux x86-64 ELF64 (static PIE & dynamic `.so`)**, **Linux AArch64 ELF64 + NEON**, **macOS Apple Silicon Mach-O 64 (`LC_UUID`/`LC_BUILD_VERSION`/Ad-Hoc SHA-256)**, **WebAssembly 1.0 + SIMD128 (`.wasm`)**, and **`.snb` bytecode** for instant VM execution.

---

## 🚀 Quick Start

### 1. One-Line Install, Package Managers & Official Editor Extensions

**Option A — One-Line Official Installer (Windows PowerShell & Linux x86-64 shell — no admin required):**
```powershell
# Windows (downloads snc.exe, adds PATH, registers .sn/.snb Explorer icons)
irm https://synapse.minseok.online/install.ps1 | iex
```
```bash
# Linux x86-64 (downloads native self-hosted snc-linux-x86_64)
curl -fsSL https://synapse.minseok.online/install.sh | sh
```

**Option B — Package Managers (Scoop / WinGet):**
```powershell
# Scoop 1-line install (auto-registers PATH & .sn/.snb icons)
scoop install https://synapse.minseok.online/scoop.json
# Or add the official Scoop bucket:
scoop bucket add synapse https://github.com/synapse-sn/synapse-lang
scoop install synapse

# WinGet (validated v1.6.0 manifest in packaging/winget/manifests/s/SynapseSN/SynapseLang/5.2.0)
winget validate --manifest .\packaging\winget\manifests\s\SynapseSN\SynapseLang\5.2.0
```

**Option C — Standalone Single Binary & Editor Extensions:**
Download `snc.exe` (`2,013,184 B`, Windows `--release --icon assets\synapse.ico` 3-Stage Fixed Point) or `snc-linux-x86_64` (`1,979,733 B`, Cross-OS Self-Hosting Fixed Point) from [v5.2.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v5.2.0). No Cargo, Rust, LLVM, or MSVC toolchain is required.

```powershell
# Verify Windows SHA-256 checksum (v5.2.0 --release --icon 3-Stage Fixed Point)
Get-FileHash .\bin\snc.exe -Algorithm SHA256
# Expected: 08E783E2162DE8A0F5133225FE0B95A05621BC16298E6966BD58B0451F232574
# Linux snc-linux-x86_64 SHA-256 (Cross-OS Fixed Point):
# Expected: 73D8CCDD83C67F45D9947340200C13E11350122FFBD3BCA91AE0E5DA20A8A2AD

# Install from Visual Studio Code Marketplace (official, v5.2.0)
code --install-extension synapse-sn.synapse-snc

# Or install from Open VSX Registry (VSCodium / Cursor / Windsurf): synapse-sn.synapse-lang
```

### 2. Initialize, Verify, Build & Run
```powershell
.\bin\snc.exe init my_app
cd my_app

# Strict Micro-TCB verification (zero unsafe, SMT contract + Ownership v2 + Effect checks)
..\bin\snc.exe verify src\main.sn --strict --forbid-unsafe

# Instant bytecode VM run (with fused superinstructions) or native release build with Perfetto trace
..\bin\snc.exe run src\main.sn --vm --sandbox --leak-fail
..\bin\snc.exe build src\main.sn --release --incremental --trace build_trace.json -o out\my_app.exe

# Opt-in --hardened build (injects deterministic loop fuel trap for untrusted code; 0 overhead by default)
..\bin\snc.exe build src\main.sn --hardened --fuel 10000000 -o out\my_app_hardened.exe
```

### ✨ What's New in `v5.2.0`
- **ARM64 ISA & SSA 1024-Local Upgrade (`snc_arm64.sn`, `snc_ssa.sn`)**: Fixed AArch64 extended-register `SP` arithmetic (`ADD/SUB (extended register)` `UXTX` for `fsz >= 4096` & `off >= 32760`), implemented missing SSA opcodes (`SXTW`, `f32<->f64`, `mem_get/set_f32`), expanded SSA local variable capacity `256 → 1024` (unblocking 320-local ARM64 builds verified live on `qemu-aarch64`), and hardened SSA `let own` against custom `Drop` structs, non-entry declarations, and reassignments.
- **Preprocessor & SourceMap Integrity (`snc_traits.sn`, `snc_cfg.sn`, `snc_macro.sn`, `snc_generics.sn`)**: Added `'...'` char-literal and `/* ... */` block-comment awareness to `tr_skip_balanced` and all preprocessor passes; unified 8MB tail limits and added `// @sn_file <generated:...>` markers for synthesized derive/generic tails.
- **`async fn` v2 & Cross-Platform `std/` (`snc_async.sn`, `std/async_io.sn`, `std/sync.sn`, `std/async_rt.sn`, `std/thread.sn`, `std/json.sn`)**: Expanded `async fn` to 128 locals/steps with explicit overflow errors, `else if` chains, `while` `break`/`continue`, original `effects` & line-number preservation, and underscore/`borrow()` `E87` checks; made `std/async_io.sn` cross-platform (`WSAPoll` / POSIX `poll` / static fallback), wired Linux GNU `usleep`/`sched_yield`/`pthread_self`, eliminated `std.sync` ↔ `std.thread` (`os_mutex_*`) symbol collision, and fixed `json_b_i64(i64::MIN)` + control-char escaping.
- **Tooling & Build Correctness (`snc_cli.sn`, `snc_lsp.sn`)**: Upgraded `--incremental` to `b4:` full-content SHA-256 + all flags/icon hash (fixing stale builds on imported module body edits); added `#[cfg]` pre-pass & relative-dir preservation to `snc test`; cross-platform `snc bootstrap` & clean `snc init .`; multi-file `file:///` URI `Go to Definition` and host-aware target in `snc lsp`.

### ✨ Highlights from `v5.1.1`
- **ARM64 Backend Soundness Patch (`selfhost/snc_arm64.sn`)**: Fixed `OP_SELECT(32)` operand/encoding inversion (`CMP X11(cond), XZR; CSEL X9, X9(tv), X10(fv), NE` = `0x9A8A1129`, fixing nested `f64` `else if` expressions on ARM64), added critical-edge PHI trampolines (`a64_has_edge_phis` / `a64_emit_edge_phis`) to `BR(61)`, and switched `FCMP(31)` `<`/`<=` to IEEE-754 NaN-safe condition codes (`MI(4)` / `LS(9)`). Verified live under `qemu-aarch64` in CI on both `v5_1_arm64_test.sn` and `v4_1_0_hardening_ed25519_test.sn`.

### ✨ Highlights from `v5.1.0`
- **P0 Multi-File SourceMap, `#[cfg]` Complex Predicates & Unified `std/`**: Inline `// @sn_file` SourceMap resolving exact `file:line:col` across imported modules + LSP safe range mapping + 8MB preprocessor buffers; `#[cfg(all/any/not/target_env)]` + `b3:` target-aware incremental cache; unified cross-platform `std/sync`, `std/env`, `std/thread`, `std/net`, `std/async_rt` (cancellation-safe recursive `fut_free` with state-bit ownership flags); Linux x86-64 `rt_alloc` REX fix, native `dll_call0..4` indirect calls, and automatic `0755` ELF permissions.
- **P1 SSA-O3/ARM64 `enum`/`match`/`let own`, Generalized `async fn` & Linux Self-Hosting**: Native SSA-O3 lowering for `enum`/`match` (`E83` exhaustiveness) and top-level `let own` auto-drop + ARM64 `LOAD_OFF`/`STORE_OFF`; arbitrary nested `while`/`if`/`else` + multi-`.await` + early `return` + `pub async fn` state machine + static `E87` (`SN-ASYNC-001`) borrow-across-`.await` guard; **Linux x86-64 native `snc-linux-x86_64` self-hosting bit-identical to Windows cross-build (`CROSS_OS_FIXED_POINT=True`)**.
- **P2 1024 Locals + Windows 4KB Stack Probe, VM v4 `CMP_JZ` & 3-Hop SMT**: Compiler & VM local capacity expanded `256 → 1024` with Windows x64 4KB `__chkstk`-style stack probing for `>= 4KB` frames (0 overhead below 4KB); `.snb` v4 fused same-line `BLT_LOC_LOC_JZ`/`BLE_LOC_LOC_JZ` superinstructions; 3-hop Bellman-Ford Sparse Difference-Graph SMT closure with overflow & negative-cycle guard.
- **P3 CI, VS Code Extension `5.1.0` & Packaging**: Upgraded CI with Linux native self-hosting bit-equality check & `diff_fuzz --cases 50`; removed legacy `editors/vscode/`; added `--trace` and `--hardened` commands + `cfgos`/`asyncfn`/`slotpool`/`mpmcring` snippets to `editors/vscode-synapse/` (`5.1.0`); dual Windows (`snc.exe`) + Linux (`snc-linux-x86_64`) GitHub Release assets.

### ✨ Highlights from `v5.0.0`
- **P0 Memory & Stdlib Overhaul**: 7-size-class O(1) Slab+FreeList allocators with atomic spinlocks & zero-init on reuse for Linux x86-64 & ARM64; full WASM free-list traversal (30,000 alloc/free cycles in 1×64KB page); `ctx_reset(c)` zero-leak REPL/RPC context reuse; 64-bit SplitMix64 interleaved `std/map.sn`, `try_get`/`try_pop` APIs, bulk `std/str.sn`, and idle backoff `std/async_rt.sn`.
- **P1 SMT, VM & Profiling**: Sparse Difference-Graph SMT (`x - y <= c`, 1-hop transitive proofs for strict `ensures { result < n }`); jump-target-safe VM superinstructions (`ADD_LOC_IMM`/`ADD_LOC_LOC`) + Sentinel `HALT`; 0-Dep `--trace <file.json>` Chrome Trace Event JSON (`ui.perfetto.dev`); `std/handle.sn` (64-bit `GenHandle` & No-OOM `SlotPool`); IEEE 754-2008 `f64_min_precise`/`f64_max_precise`.
- **P2 Language & SSA Core**: `#[cfg(target_os/target_arch/not(...))]` conditional compilation; loop-aware `while cond { let v = expr.await; ... }` state machines; SSA-O3 native array literals `[...]` & indexing `arr[i]` + `hdr_bb` auto-vectorization soundness fix.
- **P3 Multicore & Hardening**: `std/ring.sn` (128B `CachePadded` Vyukov Lock-Free MPMC `BoundedRing` + non-recursive "Join the Party" backpressure); opt-in `--hardened` / `--fuel <N>` native loop fuel trap (`ud2`); Rustc-style span gutter & `^^^` caret diagnostics.

---

## 📊 Verified Benchmarks vs `rustc -C opt-level=3`

Same-machine Windows x86-64 verification on [`examples/bench_vs_rust.sn`](./examples/bench_vs_rust.sn) (all 4 checksums bit-identical):

| Workload | Synapse `v4.3.0` | **Synapse `v4.5.0` (`--release`)** | Rust (`rustc -C opt-level=3`) | Result |
| :--- | :---: | :---: | :---: | :---: |
| **`bench_tight_loop(200M)`** | 15 – 16 ms | **15 – 16 ms** (AVX2 8-lane) | 30.3 ms | **2.0× faster** |
| **`fib(38)`** | 93 – 94 ms | **93 – 94 ms** (2-level leaf inline) | 92.9 – 93.3 ms | **Tied (1.00×)** |
| **`bench_cgo_loop(100M, 7)`** | 94 – 109 ms | **94 – 109 ms** (Reg-resident Magic Mul) | 118.8 – 121.5 ms | **1.26× faster** |
| **`tail_sum(100M)`** | 0 ms | **0 ms** (SCEV / TCO) | 0.0 ms | **Tied** |
| **Total (Best of 3 runs)** | 203 ms | **203 ms** | 242.3 ms | **1.19× faster overall** |
| **Self-Compile (`snc_self.sn`)** | 5,173 ms (`2.09 MB`) | **5,407 ms (`1.84 MB`, -11.9% smaller)** | — | **SSA-O3 `OP_STR` + 8K tables** |
| **SNN v2.0 (`16→16→4, T=8`, 10k)** | 110 ms | **94 ms** (`9.4 µs`/infer, **106k/s!**) | — | **4-way unroll + AVX2 zero/copy** |

---

## 🎯 Build Targets (8 Native & Portable Formats)

```powershell
# Windows x86-64 PE32+ executable (ASLR/DEP/HighEntropyVA, default)
snc build app.sn --release -o app.exe

# Windows x86-64 PE32+ DLL (.edata exports + full KERNEL32/multi-DLL .idata)
snc build core.sn --dll -o core.dll

# Linux x86-64 static PIE ELF64 (verified live on Oracle Linux 9 x86_64)
snc build app.sn --target elf64 --release -o app_linux

# Linux x86-64 dynamic PIE / shared library (.so, System V AMD64 ABI)
snc build app.sn --target elf64-dyn -o app_linux_dyn
snc build lib.sn --target elf64-so -o libcore.so

# Linux AArch64 static ELF64 + NEON 128-bit + full file/stdout syscalls (verified on Docker linux/arm64)
snc build app.sn --target arm64-linux -o app_arm64

# macOS Apple Silicon ARM64 Mach-O 64 (LC_UUID + LC_BUILD_VERSION + Ad-Hoc SHA-256 CodeDirectory)
snc build app.sn --target arm64-macos -o app_macos

# WebAssembly 1.0 + SIMD128 (.wasm) + optional WIT/JS glue (--wit)
snc build mod.sn --target wasm --wit -o mod.wasm

# Portable Bytecode (.snb) for instant VM execution
snc build app.sn --target bytecode -o app.snb
```

---

## 💻 CLI Reference

| Command | Description |
| :--- | :--- |
| `snc init [dir]` | Scaffold `synapse.toml` and starter `src/main.sn` |
| `snc build <in.sn> [--release] [--incremental] [--lto] [--trace <f.json>] [--hardened] [--fuel <N>] [--icon <f.ico>] [--target <t>] [--debug] [-o <out>]` | Build native PE32+ (with `.rsrc` icon embedding)/ELF64/ARM64/Mach-O/WASM/bytecode with `b4:` full-content SHA-256 incremental cache |
| `snc check <in.sn> [--strict] [--json] [--no-cache]` | Fast incremental type, effect & Ownership v2 checker with AI Fix-It JSON |
| `snc verify <in.sn> [--strict] [--forbid-unsafe]` | Strict Micro-TCB audit (0-unsafe enforcement, SMT relational contracts, effect isolation) |
| `snc run <in.sn> [--vm] [--sandbox] [--leak-fail] [--json]` | Run natively or inside the generational memory-guarded bytecode VM |
| `snc test <test.sn> [--vm] [--sandbox] [--leak-fail]` | Auto-discover and run `pub fn test_*()` suites |
| `snc eval "<expr>" [--json] [--sandbox]` / `snc repl` / `snc vm-rpc` | Immediate expression eval, interactive REPL, and persistent NDJSON AI/MCP worker |
| `snc pkg <search\|publish\|install\|list\|add\|sync\|lock\|verify\|resolve\|keygen\|sign-pk\|verify-pk>` | Central Registry client + lockfiles + **0-Dep RFC 8032 Ed25519** signing (`advapi32` / `/dev/urandom` CSPRNG) |
| `snc lsp` | 0-Dep stdio JSON-RPC 2.0 **LSP 3.0** server (diagnostics, hover, definition, references, **real `rename`**, **type-inferred `inlayHint`**, **diagnostic-aware `codeAction`**, completion) |
| `snc dap` | 0-Dep stdio JSON-RPC **DAP** server backed by `snc_vm` (`launch` execution, `stackTrace`, `variables`, `next`/`stepIn`, live **`evaluate`**) |
| `snc cimport` / `rsimport` / `cppimport` / `bindgen` | Zero-overhead C / Rust (`catch_unwind`) / C++ (`try/catch`) / Tauri v2 binding generators |
| `snc evolve` / `snc snn` | Time-series self-evolution ledger & deterministic Q16.16 LIF+STDP SNN test predictor |
| `snc hash <file>` / `snc trace <dbg> <rva>` / `snc bootstrap` / `snc clean` | FIPS 180-4 SHA-256, crash RVA symbolizer, 3-stage fixed-point bootstrap, cache cleanup |

---

## 🔐 Key Architecture Highlights (v4.0 – v4.6)

- **VS Code Extension (`.vsix`) & Central Package Registry (`editors/vscode-synapse/`, `registry/`)**:
  - Zero-npm-dependency VS Code extension bundled with `bun build` and packaged into `synapse-snc-4.6.0.vsix`, integrating `snc lsp` (stdio JSON-RPC 2.0), `snc dap` (`DebugAdapterExecutable`), TextMate grammar, snippets, and quick commands.
  - Standalone 0-Dep Bun HTTP Registry server (`bun run registry/server.ts`, `GET /health`, `/index.jsonl`, `/api/v1/search`, `/api/v1/packages/:name`, `/packages/:name/:ver/:file`, `POST /api/v1/publish`) paired with built-in `snc pkg search|publish|install` featuring SemVer resolution and mandatory SHA-256 + RFC 8032 Ed25519 tamper rejection.
- **Modular Compiler Architecture (`snc_self.sn` 4,703 LOC + `snc_runtime_x64.sn` + `snc_cli.sn`)**:
  - Extracted Win64/Linux ELF64 x86-64 runtime emitters (`selfhost/snc_runtime_x64.sn`) and CLI subcommand handlers (`selfhost/snc_cli.sn`), reducing `selfhost/snc_self.sn` by **-28.4%** while maintaining 3-stage bit-identical fixed-point self-hosting (`fns=798`, `smt=0`).

- **Full-Coverage SSA-O3, 8K Capacity & AVX2/FMA3/NEON (`snc_ssa`, `snc_ssa_opt`, `snc_regalloc`, `snc_autovec`, `snc_arm64`)**:
  - String literals (`OP_STR` RIP-relative LEA / ARM64 `ADR`) and `impl` method calls promoted directly to SSA-O3 + LICM; 4× expanded compiler tables (`8,192` functions/strings/IAT, `16,384`-slot `fn_htab`, multi-error diagnostic collection).
  - **AVX2 / FMA3 (8 Patterns) & AArch64 NEON (`i64` + `f64` + `FMLA V0.2D`)**: 256-bit `vpaddq`/`vaddpd`/`vfmadd231pd` dot/AXPY, array copy & zero-fill (`vmovdqu`), induction-XOR, plus ARM64 64KB slab small-object pool (W^X RX + RW `.bss`), `arm64-macos` `SYS_gettimeofday` timer, and NEON `FMLA V0.2D` `f64` dot product.
- **Relational SMT, Live Breakpoint DAP, Cross-File LSP 3.0 & WASM Free-List**:
  - `snc_verify_smt.sn`: Variable-to-variable difference/relational bound propagation (`var1 <cmp> var2`) and monotone loop invariant preservation (`i = i + k` preserves lower bound).
  - `snc_dap.sn` + `snc_vm.sn`: True live breakpoint pausing (`setBreakpoints`), line-by-line `next`/`stepIn`/`continue` execution, and real runtime local variable inspection.
  - `snc_lsp.sn` & `snc_pkg_lock.sn`: Workspace cross-file `references` & `rename` across open documents, plus compound/diamond SemVer constraint resolution (`>=1.2.0,<2.0.0`, `snc pkg resolve <r1> <r2> <v>`).
  - `snc_wasm.sn`: 16-byte header O(1) free-list allocator (`mem_free` reuses freed blocks without growing linear memory).
- **Production Standard Library (`std/snn.sn` v2.0, `std/json.sn` v2.0, `std/https_posix.sn`, `std/async_io.sn`)**:
  - Deterministic Q16.16 SNN v2.0 (`9.4 µs`/infer, bidirectional LTP/LTD STDP, refractory/homeostasis, streaming, `"SNS2"` serialization, PGO hot-tier bridge), nested JSON v2.0 parser (`f64`/objects/arrays) & serializer, POSIX HTTPS client, and `WSAPoll` non-blocking socket Future + `fut_timeout`.
- **0-Dep Cryptographic Supply Chain (`snc_ed25519.sn`, `snc_pkg_lock.sn`)**:
  - Pure `.sn` FIPS 180-4 SHA-512 + TweetNaCl 16×16-bit $GF(2^{255}-19)$ RFC 8032 Ed25519 verified bit-exact against official RFC 8032 Test Vectors #2 and #3.
- **Modern Ergonomic Language Features (`snc_generics.sn`, `snc_traits.sn`, `snc_macro.sn`, `snc_async.sn`)**:
  - Full Generic Monomorphization (`struct Box<T>`, `fn id::<T>`), Trait 2.0 (`dyn Trait` vtables, associated types, `where` bounds), hygienic `macro_rules!`, `?`, `if let`, `while let`, and first-class multi-statement `let v [: f64] = if ... else if ... else ...;` expressions.
- **3-Stage Bit-Identical Self-Hosting**:
  - `snc_self.sn` + modular compiler crates (`snc_lexer`, `snc_pe_elf`, `snc_arm64`, `snc_macho`, `snc_ed25519`, `snc_ssa*`, `snc_regalloc`, `snc_autovec`, `snc_lsp`, `snc_dap`, `snc_vm`, ...) compile themselves to bit-identical fixed point (`SHA256(Stage2) == SHA256(Stage3)`) while passing `--strict --forbid-unsafe` (`smt=0`, `unsafe=0`).

---

## 🔄 3-Stage Self-Hosting Bootstrap

```powershell
.\bin\snc.exe build selfhost\snc_self.sn --release -o build\snc1.exe
.\build\snc1.exe build selfhost\snc_self.sn --release -o build\snc2.exe
.\build\snc2.exe build selfhost\snc_self.sn --release -o build\snc3.exe
# Verify bit-identical fixed point:
(Get-FileHash build\snc2.exe).Hash -eq (Get-FileHash build\snc3.exe).Hash
# Strict Micro-TCB self-audit:
.\build\snc3.exe verify selfhost\snc_self.sn --strict --forbid-unsafe
```
