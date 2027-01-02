# Changelog

All notable changes to the `synapse-lang` npm distribution package are documented in this file.

## [9.1.0] - 2027-01-02 (Quad-Precision `F128` & Full-Codebase Hardening)

### Added
- **First-Class 106-bit Quad-Precision `F128` (`std/f128.sn`, `selfhost/snc_f128.sn`, 5-Target Runtime)**: Zero-heap `#[value] F128` (`hi`/`lo` Double-Double), 34-digit scientific & `_f128` literals, operator overloading (`+`/`-`/`*`/`/`/unary `-`/`Display`), high-precision `F128::pi()`/`sin`/`cos`/`tan`/`atan2`/`sqrt`/`exp`/`log`/`pow`, and identical Double-Double runtime across x86-64 (FMA3 & 0-VEX SSE2), Linux/macOS ARM64 (`FMADD`), WebAssembly, Bytecode VM, and Browser WASM Playground.
- **Browser WASM Playground `v9.1` Parity (`crates/sn-playground-wasm`)**: Added 1st-class tuples, Pattern Matching 2.0 (OR/range/guard/tuple destructuring), operator overloading & `Display`, default trait methods, 1st-class `String`/`str` methods, mutable `FnMut` shared-cell captures, `&self`/`&mut self` & `Iterator` `for`-loops, binary/octal/scientific/`_f128` literals, and built-in 106-bit `F128` math (`23/23` unit tests PASS).
- **Rust Dual-TCB Float IR Parity (`crates/sn-*`)**: Added native `f64` MIR literals & arithmetic (`MirExpr::Float`, `FAdd`/`FSub`/`FMul`/`FDiv`) across `sn-mir`, `sn-typeck`, `sn-verify`, `sn-native` (SSE2), and `sn-wasm`, plus restored `SN-TYPE-002` `Result<T, E>` compatibility checking and LSP `(line, col)` diagnostics (`35/35` Dual-Verify cases, `0` divergences).
- **`std/` v9.0 Modernization (`69/69` Strict Audit PASS)**: Native `f64` helpers & IEEE-754 predicates in `std/float.sn`, zero-heap `#[value]` `RangeIter`/`SliceIter`/`Slice` in `std/iter.sn` & `std/slice.sn`, full string utilities (`str_find`/`contains`/`replace`/`split`/`to_lower`/`to_upper`/`parse_f64`) in `std/str.sn`, tag-checked `ValOption`/`ValResult` helpers, and consolidated `*_posix.sn` delegation wrappers.

### Fixed & Hardened
- **IEEE-754 Math, AutoVec & Codegen Correctness (Track A)**: Fixed `std/math.sn` `f64_exp` missing Horner `+ 1.0`, `f64_sin`/`cos`/`tan`/`atan2`/`log`/`pow` edge cases, AVX2 AutoVec mask/reduction bugs, backend spilling & register edge cases, and frontend dynamic `sbuf_*` buffer safety.
- **SMT 2.0, Security Tags & Tooling Hardening (Track B)**: Hardened SMT 2.0 division-by-zero / `f64 /` / `#[total]` termination soundness, closed `Secret<T>`/`Tainted<T>` effect & laundering bypasses, upgraded `sn-sec v9.1.0` (18 SARIF 2.1.0 rules), and hardened `snc fmt`/`lint`/`lsp`/`dwarf`.
- **Cross-Platform Stdlib Parity & Security (Track C)**: Eliminated stubs in WASAPI/CoreAudio/ALSA audio and X11/Cocoa/Win32 UI, added mixed int+float FFI (`dll_call_i2f1`/`dll_call_i2f64` for SQLite `sqlite3_bind_double` & CoreText), expanded Linux Seccomp-BPF blocked syscall filters (`24`/`26`), and standardized `FNV-64` offset basis (`0xCBF29CE484222325`) with re-verified RFC 8032 Ed25519 signatures.

## [9.0.1] - 2027-01-01 (Bugfix Patch — Compiler `clos_str` & Zero-WebView UI)

### Fixed
- **BUG-01 (`selfhost/snc_clos_str.sn`)**: Replaced fixed 4096B/2048B heap buffers with dynamic slice-proportional allocation + auto-grow, eliminating `STATUS_HEAP_CORRUPTION (0xC0000374)` when compiling `>4096B` string literals alongside `str` parameters/methods.
- **BUG-02 (`std/ui_dom.sn`, `std/ui_layout.sn`)**: Removed root/overflow-hidden wheel fallback; mouse wheel now scrolls only `overflow: scroll|auto` ancestors clamped to real content height (`max(content_h - inner_h, 0)`) with scroll bubbling and no flex-shrink squashing inside scrollable containers.
- **BUG-03 (`std/ui_layout.sn`)**: Prevented percentage children (`w-full`/`100%`) from inflating `auto`/`flex-1` parent intrinsic size in Pass 1 and re-resolved percentage dimensions in Pass 2 against the final parent box.
- **BUG-04 (`std/ui_css.sn`)**: Tracked parenthesis depth when parsing `border` shorthand so functional colors with spaces (e.g. `border: 1px solid rgba(255, 255, 255, 0.10)`) parse accurately.
- **BUG-05 (`std/ui_dom.sn`, `std/ui_input.sn`)**: Added full UTF-8 caret editing for built-in `<input type="text">` (`←`/`→`/`Home`/`End`/`Delete`/`Ctrl+A`, click hit-testing, horizontal scroll sync, caret & select-all rendering).

## [9.0.0] - 2027-01-01 (5 MiB Frontier — Full Language, SMT 2.0, Parallel CLI & Native Debug)

### Added
- Bundled `snc v9.0.0 (5 MiB Frontier)` binaries (`2.18 MiB` / `2,289,152 B` 3-Stage Fixed Point — `2.82 MiB` under the 5 MiB ceiling, `1,372 fns | smt=0 | 0 unsafe | 0 O3 fallbacks | 10/10 Strict Security Audit`):
  - **Value Semantics & Zero-Heap Containers**: `stack_alloc` + `__ptr_cast`, multi-field value `struct`s, tagged-union value `enum`s, and value-stride `Vec<T>` / `ValOption<T>` / `ValResult<T, E>` alongside 8× expanded compiler table ceilings.
  - **First-Class Tuples & Pattern Matching 2.0**: Multi-element tuples `(T1, T2, ...)` with `.0`/`.1` indexing, destructuring `let (a, b) = ...`, OR-patterns `A | B`, range patterns `1..=5`, match guards `if cond`, nested destructuring, and `E83` exhaustiveness checking.
  - **Default Trait Methods, Operator Overloading & `Iterator` Protocol**: `trait` default implementations, `Add`/`Sub`/`Mul`/`Div`/`Eq`/`Ord`/`Display` overloading (`f"{obj}"`), and zero-overhead `Iterator` (`for x in iter` + `.map`/`.filter`/`.fold`/`.take`/`.sum`).
  - **Unlimited Closure Captures (`FnMut`) & First-Class `String`/`str`**: Up to 64 captured bindings including mutable `FnMut` state, plus ergonomic `String` methods (`push`, `concat`, `slice`, `split`, `trim`, `contains`, `replace`, `len`).
  - **Unified HIR & Multi-Arch Layout Optimization**: Expression-valued `if`/`match` + nested `f"..."`, `#[packed]` struct layout + `size_of`/`align_of`/`packed_size_of`, and x64/ARM64/WASM layout optimizations.
  - **Parallel Multi-File CLI (`-j N`) & `b7` Function-Level SMT Cache**: Zero-shell parallel runner (Windows `CreateProcessW` / POSIX `fork+execvp` pool with deterministic output replay) and function-granular SHA-256 incremental verification (`--incremental`).
  - **SMT 2.0, Native DWARF v5 / PDB, `snc lint` & Workspace LSP 3.0**: 128-edge 5-hop Difference Graph + Octagon sum constraints (`x + y <= c`) + automatic 2-pass loop-invariant inference + proof-guided BCE; DWARF v5 (`DW_TAG_structure_type`/`DW_OP_fbreg`) + MSF 7.0 PDB (`TPI`/`S_REGREL32`) + CodeView v2; `snc fmt` import sorting & `snc lint` (`L01`–`L05`, `--fix`, `--json`, `--deny-warnings`); LSP 3.0 `signatureHelp`, `semanticTokens/full`, 64-doc sibling workspace auto-indexer, and executable `WorkspaceEdit` Quick Fixes.

## [8.0.0] - 2026-12-31 (Final LTS — Feature Complete)

### Added
- Bundled `snc v8.0.0 Final LTS` binaries (`1.84 MiB` / `1,927,680 B` 3-Stage Fixed Point — **`-251 KB` leaner than `v7.0.0`**, `1,214 fns | smt=0 | 0 unsafe | 0 O3 fallbacks`), completing the final LTS feature set:
  - **DX & Generic Collections**: Type-aware `f"..."` string interpolation (`Secret<T>` blocked via `E82`, `Tainted<T>` propagated via `E81`), generalized `if let`/`while let` for arbitrary & generic enums, and zero-bloat generic standard collections (`Vec<T>`, `Map<K, V>`, `Option<T>`, `Result<T, E>`).
  - **Official Formatter (`snc fmt` + LSP `textDocument/formatting`)**: Deterministic, idempotent (`fmt(fmt(x)) == fmt(x)`), comment/generic/lifetime-preserving fail-closed formatter (`--check`, `--write`, `--stdout`).
  - **Ultra-Lightweight Native Container (`std.container` + `snc box`)**: Zero-Docker process isolation over Linux namespaces/`seccomp-bpf`/`setrlimit`/`execve` (0-shell), Windows Job Objects (`JOB_MEMORY`, `ACTIVE_PROCESS`, `PROCESS_TIME`, `KILL_ON_CLOSE`, atomic timeout termination), and cross-OS deterministic VM sandbox (`snc box run --vm`) with fail-closed `--strict-isolate`.
  - **Final Gap Closure**: Linear-scan spill-slot coloring (`-253 KB` x64 / `-410 KB` ARM64), non-entry ARM64/x64 SSA `let own` RAII (`E129` eliminated), zero-shell in-memory `std.https_posix` (`libcurl` + `fmemopen`), and Browser WASM Playground `v8.0` parity (`458,608 B`, 0 external crates).
- **Official LTS Freeze**: Feature-complete milestone; subsequent `v8.0.x` releases are maintenance & security patches only.

## [7.0.0] - 2026-12-30

### Added
- Bundled `snc v7.0.0` binaries (`2.08 MiB` / `2,179,072 B` 3-Stage Fixed Point, `1,158 fns | smt=0`) delivering the complete **Track C (C-1 / C-2 / C-3)** architecture upgrade:
  - **Track C-1 Type System**: Multi-pass Generics v2 (nested generic structs, method generics, cross-module monomorphization, `where` trait bounds `E102`), explicit lifetime `'a` outlives checker (`E103`), and strict Trait contract validation with 0-leak static type-tag `dyn Trait` (`E104`).
  - **Track C-2 Practical Ecosystem**: 4 new standard library modules (`std.regex`, `std.time`, `std.fs_ext`, `std.sqlite` — **68 modules total**), cross-platform real-time audio stream I/O (WASAPI / CoreAudio / ALSA + headless VM ring), and native macOS Cocoa+CoreText / Linux Wayland·X11+FreeType GUI with CSS `rgb()`/`rgba()`/`hsl()`/`hsla()`, `<svg>`, and wheel routing.
  - **Track C-3 Dual-Implementation Verification**: Synchronized 0-external-crate Rust Reference Micro-TCB (`sn-core` 352 lines) to `.snmir` v2 (`snc verify --emit-snmir <out.snmir>`) with `scripts/dual_verify.py` (35 cases + 31 SHA-256 tamper-sealed `.snmir` round-trips + 4 pure stdlib modules, 0 divergences).

## [6.4.0] - 2026-12-30

### Added
- Bundled `snc v6.4.0` binaries (`1.98 MiB` / `2,072,576 B` 3-Stage Fixed Point, `1,095 fns | smt=0`) with WASM Import/Host-Call/`call_indirect` + WASI Preview 2 WIT & JS/TS ESM bindgen, DWARF5 / PDB / live breakpoint `snc dap`, Apple Silicon Mach-O 14-Cmd + multi-page SHA-256 CodeDirectory, and full `sn-sec` binary audit coverage.

## [6.3.0] - 2026-12-30

### Added
- Bundled `snc v6.3.0` binaries (`2.08 MiB` / `2,176,512 B` 3-Stage Fixed Point, `1,067 fns | smt=0`) with **Architecture & Security Hardening**:
  - **Algebraic Effects v2**: Expanded to 16 params / 8 perform args with explicit `E98` overflow check, typed `f64`/`Secret`/`Tainted` state-frame preservation, 1-shot expression-position `resume(k, v)` with 0-leak linear ownership, and `fiber_sched_free` pending fiber cleanup.
  - **ARM64 ELF64 `ET_DYN` PIE, ±4 GiB `ADRP+ADD` & `impl` Methods**: Upgraded Linux AArch64 output to position-independent `ET_DYN` with dynamic 64KB-aligned `.bss` (removing the 4 MiB ceiling), PIE-invariant `ADRP+ADD` addressing, and full `impl` method compilation.
  - **Enhanced `sn-sec` (`50.5 KiB`, 18 SARIF 2.1.0 rules)**: Added ARM64 `ET_DYN`/`PT_GNU_STACK` inspection and `.snb` bytecode opcode/jump/superinstruction verification (`SN-SEC-304`) plus FFI/non-PIE advisory (`SN-SEC-305`).

### Security
- **Frozen Island Static + Runtime Read-Only Guard**: Ownership checker (`E91`) blocks writes to pre-freeze island pointers and aliases; `mem_freeze_ro` transitions VM chunks to `READONLY_FROZEN` trapping writes with `E_VM_READONLY_WRITE (115)` while compiling to a zero-cost no-op in AOT/WASM/ARM64.
- **Unified VM Verification & FFI Pointer Whitelist**: `--vm` and `--sandbox` now share `vm_build_or_load_pol` (strict SMT, `--forbid-unsafe`, `--require-unsafe-blocks`, `Secret`/`Tainted` CT audit, policy-salted `.snb` cache keys) and reject forged non-FFI integer pointers (`E_VM_OOB 109`).
- **Container Information-Flow Hardening**: Tracks `Container-Secret` and `Container-Tainted` propagation across structs, arrays, raw buffers (`mem_set_*` → `mem_get_*`), closure captures, `dll_call2..12` / `dll_call_f64_1..4` / `extern "C"`, and WASM/ARM64 backends.
- **Tightened `@fbip`, `defer`, and `--require-unsafe-blocks`**: `@fbip` forbids `mem_alloc` and requires in-place reuse (`E94`), `defer` blocks undergo LIFO double-free/UAF ownership verification, and `--require-unsafe-blocks` scans user `use` modules and `*p = ...` dereference assignments.

## [6.2.0] - 2026-12-29

### Added
- Bundled `snc v6.2.0` binaries (`2.04 MiB` / `2,141,184 B` 3-Stage Fixed Point) with **Blood × Rattle Frontier** upgrades: resumable 1st-class Algebraic Effects (`effect`/`eff fn`/`perform`/`handle`/`resume`/`resume_clone`/`abort` + `std.effects` cooperative fibers, `E97`–`E99`), built-in `snc_vm` `const fn` CTFE & `const_table` `.rodata`/WASM Data Section baking (`E100`–`E101`), `quick-specialize` (`8.75x` measured speedup), ARM64 NEON `f64x2` SLP, and WASM `SIMD128 f64x2`.
- Pure `.sn` 0-dependency security scanner **`sn-sec`** (`48 KB`, 17 `SN-SEC-*` rules, PE/ELF/WASM/`.snb`/`.snx`/`.snp` binary `W^X` verification, SARIF 2.1.0 output) and 4-track independent security fuzzer (`scripts/sec_fuzz.py`).

### Security
- Resolved 25 security hardening findings across compiler, VM, WASM linear memory write guards (`[0..heap_min)` trap), WASM `defer` lowering, `Secret<T>`/`Tainted<T>` return laundering checks, `macro_rules!` `--forbid-unsafe` scanning, SMT `&mut`/overflow guard soundness, frozen island alias tracking, ARM64 ELF64 `PT_GNU_STACK` NX, and `.snb` v5 loader bounds (`1,045 fns | smt=0`).

## [6.1.0] - 2026-12-29

### Added
- Bundled `snc v6.1.0` binaries (`1.99 MiB` / `2,082,304 B`, `-81.4 KB` smaller than prior baseline) with 100% general-purpose speed passes beating `rustc -C opt-level=3` on both `fannkuch-redux` (`147.7 ms` vs `157.7 ms`, `5.6 KB`) and `n-body` (`170.5 ms` vs `182.5 ms`, `8.7 KB`).
- Top-pipelined 2/4-wide `f64` SLP vectorization (`vsqrtpd`/`vmulpd`/`vdivpd` AVX1 + audited `0-VEX` SSE2 fallback), multi-block SESE small unroll, hot inner loop 1-iter peeling, reverse IV strength reduction, Pattern `7-fast` XMM copy, remaining-span linear scan spiller, and XMM remat memory-operand folding.
- Includes all `v6.0.0` Blood + Rattle hardening: O3 Translation Validation (`0` fallbacks), `Secret<T>` constant-time checks (`--check-ct`), proof-guided BCE, Model Checker (`snc verify`), `b6:` early-cutoff cache, Seeded VM (`--seed`/`--trace-tail`), and Mach-O/Linux `elf64-dyn` hardening (`1,000 fns | smt=0`).

## [5.5.0] - 2026-12-28

### Added
- Bundled `snc v5.5.0` binaries with full AOT + VM parity (`prop_*` auto-discovery, `--seed`/`--cases`/`--replay`/`--incremental` multi-file `b5:` cache, `--mock-time` deterministic clock bridge, `smtWitness` JSON verdicts).
- `#[derive(Json, Cli, SqlRow)]` extended to `i64`/`f64`/`bool`/`str` fields; non-blocking `.await` for `race`/`timeout`; RAII `scope sc { ... }` structured concurrency (`fut_scope_free` on early return).
- Completed 100% stdlib gaps (`std.prop`: `prop_bytes`/`prop_cegar_hint`; `std.async_rt`: `rt_tick`; `std.algebra`: `DualQ16`/`IvQ16`/`GF(2^8)`; `std.snn_stream`: text causal export; `std.provide`: `loopback_register_method`/`svc_http_post`/`prov_set_http_live_hook`).

### Security
- Full SEC-01..SEC-09 hardening across stdlib, `derive(Cli)`, SMT witness reporting, and sandboxed VM bounds checks (`--strict --forbid-unsafe` 941 fns `smt=0`).

## [5.4.0] - 2026-12-27

### Added
- Bundled `snc v5.4.0` binaries with SNN v5.0 (`std.snn_jev`, `std.snn_md`, `std.snn_deep` Int8 sparse `.snqs`, `simd_i8_dot` AVX2/NEON/WASM/VM), 0-Copy SNJV v2 3-channel hybrid runtime, and `snc snn <status|bench|compile-md|keygen|sign|verify|export-md|inspect>` CLI.
- Pure `.sn` RFC 8032 Ed25519 signing/verification with strict canonical public-key & small-order validation.

### Security
- Full dual-audit security hardening (26 findings resolved): Fail-Closed Ed25519 signature verification & key pinning, binary parser bounds guards, `snc pkg install` strict verification, zeroized secret buffers, and VM builtin ID isolation (`simd_i8_dot` -> ID 109).

## [5.3.3] - 2026-12-26

### Added
- Programmatic Node.js / Bun API entrypoint (`index.js`) with full TypeScript declarations (`index.d.ts`) and package `exports` map (`resolveBinaryPath`, `runSnc`, `getPlatformKey`, `getSupportedPlatforms`).
- Marked `"sideEffects": false` and added comprehensive API documentation and `CHANGELOG.md`.

### Security
- References pre-published, already-propagated platform packages (`@minseok777/synapse-lang-win32-x64@5.3.2`, `@minseok777/synapse-lang-linux-x64@5.3.2`) with zero install scripts, zero network I/O, zero filesystem writes, and zero environment variable reads.

## [5.3.2] - 2026-12-26

### Changed
- Replaced `postinstall` remote download script with platform-specific `optionalDependencies` (`@minseok777/synapse-lang-win32-x64`, `@minseok777/synapse-lang-linux-x64`) following the `esbuild`/`biome` pattern.
- Removed all `postinstall` scripts, `node:https`/`node:http` calls, `node:fs` writes, and URL strings from runtime JS.
- Bundled 0-VEX `snc-sse2.exe` alongside `snc.exe` for instant offline SSE2 fallback on Windows x64.

## [5.3.1] - 2026-12-26

### Changed
- Updated bundled `snc` binaries to `v5.3.1` (Production Bytecode VM interpreter, `#[cfg(vm|aot)]` engine conditional compilation, OWN-ISLAND 5-tier memory, Micro-TCB `886 fns` / `smt=0`).
