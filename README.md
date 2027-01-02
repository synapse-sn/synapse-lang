# ⚡ Synapse Lang (`snc`) v9.1.0 (5 MiB Frontier — Quad-Precision & Hardening)

> **100% Pure `.sn` Self-Hosting Systems Language — Dual Engine (`AOT Native Compiler` + `Production Bytecode VM Interpreter`), `First-Class 106-bit F128 & IEEE-754 Math`, `Value Structs/Enums/Vec<T> & Pattern Matching 2.0`, `Trait Default Methods / Operator Overloading / Iterator`, `FnMut & First-Class String`, `Zero-Shell -j Parallel & b7 Cache`, `SMT 2.0 Octagon & Auto-Invariants`, `Native DWARF v5 / MSF 7.0 PDB`, `snc fmt / lint / box & Workspace LSP 3.0` — 0% Cargo / Rust / LLVM / MSVC Dependency**  
> 🌐 **Official Website & Docs**: [**sn.minseok.online**](https://sn.minseok.online) ([Playground (WASM)](https://sn.minseok.online/playground) · [Docs](https://sn.minseok.online/docs/overview) · [Install](https://sn.minseok.online/install) · [Benchmarks](https://sn.minseok.online/benchmarks) · [Examples](https://sn.minseok.online/examples))  
> ☁️ **Zero-Install Cloud IDE**: [![Open in GitHub Codespaces](https://github.com/codespaces/badge.svg)](https://codespaces.new/synapse-sn/synapse-lang)  
> 🌐 **Language / 언어**: **English (Global)** | [한국어 (Korean)](./README.ko.md)  
> **Latest Release**: [v9.1.0 (5 MiB Frontier — Quad-Precision & Hardening)](https://github.com/synapse-sn/synapse-lang/releases/tag/v9.1.0) | **npm**: [`synapse-lang`](https://www.npmjs.com/package/synapse-lang) | **VS Code Marketplace**: [`synapse-sn.synapse-snc`](https://marketplace.visualstudio.com/items?itemName=synapse-sn.synapse-snc) | **Open VSX**: [`synapse-sn.synapse-lang`](https://open-vsx.org/extension/synapse-sn/synapse-lang) | **Spec**: [SPEC.md](./SPEC.md)

> [!IMPORTANT]
> **v9.1.0 (Quad-Precision `F128` & Full-Codebase Hardening):** Ships first-class 106-bit `#[value] F128` with 34-digit `_f128` literals and 5-target Double-Double parity, full IEEE-754 `std.math` fixes, SMT 2.0 & compiler security hardening (`sn-sec` + `fmt`/`lint`/`lsp`/`dwarf`), 69/69 cross-platform `std/` strict audit parity (zero-stub WASAPI/CoreAudio/ALSA + X11/Cocoa/Win32 + mixed float FFI), and `v9.1` WASM Playground + Rust Dual-TCB float parity — all in **`2.30 MiB` (`2,407,936 B` — `2.70 MiB` headroom under 5 MiB!)**, 3-Stage SHA-256 bit-identical, **`1,442 fns | smt=0 | 0 unsafe | 0 O3 fallbacks`**, and **10/10 Strict Security Audit PASS**.

> [!NOTE]
> **Disambiguation:** This repository (`synapse-sn/synapse-lang`, compiler `snc`, file extension `.sn`) is an independent, zero-dependency, self-hosting systems programming language. It is **not affiliated with** Microsoft Azure Synapse Analytics, unrelated quantum/DSL projects named "Synapse-Lang", or other marketplace extensions such as `xzdes.synapse-lang` or `synapse-lang.synapse-language`.

`Synapse Lang` is a zero-dependency, self-hosting systems programming language uniting a **Pure-VEX/FMA3/SSE2 AOT Native Compiler** and a **Production Bytecode VM Interpreter (`--vm` / `--sandbox`)** inside a single `snc` binary. It features **OWN-ISLAND 5-Tier Hybrid Memory** (Static FBIP · Owned Island · Headerless Side-Bitmap Micro-GC · Hetero GC Domain · Frozen Island), first-class **Effects & 3-Hop SMT Contracts (`requires`/`ensures`/`effects`)**, **48kHz Zero-Alloc SNN Audio DSP**, **Zero-WebView HTML/CSS UI**, and **0-Dep RFC 8032 Ed25519 package signing**.  
A single `snc` binary compiles directly to **Windows x86-64 PE32+ (`.exe`/`.dll`)**, **Linux x86-64 ELF64 (static PIE & dynamic `.so`)**, **Linux AArch64 ELF64 + NEON**, **macOS Apple Silicon Mach-O 64 (`LC_UUID`/`LC_BUILD_VERSION`/Ad-Hoc SHA-256)**, **WebAssembly 1.0 + SIMD128 (`.wasm`)**, and **`.snb` bytecode**.

---

## 🚀 Quick Start

### 1. One-Line Install, Package Managers & Official Editor Extensions

**Option A — One-Line Official Installer (auto SHA-256 verification via `SHA256SUMS.txt`, no admin required):**
```powershell
# Windows (downloads snc.exe with automatic SSE2 fallback, verifies SHA-256, adds PATH & .sn/.snb icons)
irm https://synapse.minseok.online/install.ps1 | iex
```
```bash
# Linux x86-64 (downloads native self-hosted snc-linux-x86_64 & verifies SHA-256)
curl -fsSL https://synapse.minseok.online/install.sh | sh
```

**Option B — Package Managers (Bun / npm / Scoop / WinGet):**
```powershell
# Bun / Node.js global CLI (auto-downloads & SHA-256 verifies platform binary)
bun add -g synapse-lang

# Scoop 1-line install (auto-registers PATH & .sn/.snb icons)
scoop install https://synapse.minseok.online/scoop.json
# Or add the official Scoop bucket:
scoop bucket add synapse https://github.com/synapse-sn/synapse-lang
scoop install synapse

# WinGet (validated v1.6.0 manifest in packaging/winget/manifests/s/SynapseSN/SynapseLang/9.1.0)
winget validate --manifest .\packaging\winget\manifests\s\SynapseSN\SynapseLang\9.1.0
```

**Option C — Standalone Single Binary & Editor Extensions:**
Download `snc.exe` (`2,407,936 B`, 2.30 MiB Windows AVX2/FMA3 3-Stage Fixed Point — `2.70 MiB` under the 5 MiB ceiling!), `snc-sse2.exe` (`2,405,888 B`, 0-VEX SSE2 Baseline), `snc-linux-x86_64` (`2,402,115 B`, Static PIE ELF64), `snc-linux-aarch64` (`4,023,868 B`, Linux ARM64 PIE), `snc-darwin-aarch64` (`4,038,564 B`, macOS Apple Silicon 14-Cmd Mach-O), or the pure `.sn` security scanner `sn-sec.exe` (`59,904 B`) / `sn-sec-linux-x86_64` (`58,288 B`) / `sn-sec-linux-aarch64` (`85,012 B`) / `sn-sec-darwin-aarch64` (`98,724 B`) from [v9.1.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v9.1.0). No Cargo, Rust, LLVM, or MSVC toolchain is required.

```powershell
# Verify SHA-256 checksums (v9.1.0 5 MiB Frontier --release 3-Stage Fixed Point)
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

# Install from Visual Studio Code Marketplace
code --install-extension synapse-sn.synapse-snc

# Or install from Open VSX Registry (VSCodium / Cursor / Windsurf): synapse-sn.synapse-lang
```

### 2. Initialize, Verify, Build & Run
```powershell
snc init my_app
cd my_app

# Strict Micro-TCB verification (zero unsafe, 3-Hop SMT + Ownership + OWN-ISLAND + Effects)
snc verify src\main.sn --strict --forbid-unsafe

# Production Bytecode VM (unlimited steps, dynamic heap, closures, TCO, extern FFI) or isolated --sandbox
snc run src\main.sn --vm
snc run src\main.sn --sandbox --leak-fail

# Native release build (Pure-VEX + FMA3 + AVX2 AutoVec, or --cpu sse2 for 0-VEX baseline)
snc build src\main.sn --release --incremental --trace build_trace.json -o out\my_app.exe
snc build src\main.sn --release --cpu sse2 -o out\my_app_sse2.exe
```

### ✨ What's New in `v9.1.0` (Quad-Precision `F128` & Full-Codebase Hardening)
- **Track A — First-Class 106-bit `#[value] F128`, IEEE-754 `std.math` & Codegen Hardening (`std/f128.sn`, `selfhost/snc_f128.sn`)**: Zero-heap 106-bit Double-Double `F128` with 34-digit `_f128` & scientific literals, operator overloading (`+`/`-`/`*`/`/`/`Display`), 5-target runtime parity (x64 FMA3/SSE2, ARM64 `FMADD`, WASM, VM), full IEEE-754 fixes in `std/math.sn` (including `f64_exp` Horner constant term), AVX2 AutoVec fixes, and frontend `sbuf_*` dynamic buffer hardening.
- **Track B — SMT 2.0, Security Tags & Toolchain Hardening (`snc_verify_smt.sn`, `tools/sn_sec/`, `snc_fmt.sn`, `snc_lint.sn`, `snc_lsp.sn`, `snc_dwarf_pdb.sn`)**: Hardened SMT 2.0 division/termination soundness, closed `Secret<T>`/`Tainted<T>` effect & laundering bypasses, upgraded `sn-sec v9.1.0` (18 SARIF 2.1.0 rules), and hardened formatter/linter/LSP/DWARF emitters.
- **Track C — 69/69 Cross-Platform `std/` Parity & Security (`std/`, `tests/`)**: Eliminated audio/UI stubs across WASAPI/CoreAudio/ALSA and X11/Cocoa/Win32, added mixed int+float FFI (`dll_call_i2f1`/`dll_call_i2f64` for SQLite & CoreText), expanded Linux Seccomp-BPF blocked syscall filters (`24`/`26`), standardized `FNV-64` offset basis (`0xCBF29CE484222325`) with RFC 8032 Ed25519 re-verification, and achieved **69/69 `std/*.sn` strict verify + lint 0-warning PASS**.
- **Track D — Browser WASM Playground `v9.1` Parity, Rust Dual-TCB Float IR & `std/` v9.0 Modernization (`crates/sn-playground-wasm`, `crates/sn-*`, `std/`)**: Full `v9.0`/`v9.1` feature parity in the zero-crate Browser WASM Playground (tuples, Pattern 2.0, operator overloading, `String`/`str`, `FnMut`, `Iterator`, 106-bit `F128` — `23/23` unit tests PASS), native `f64` MIR across all Rust Dual-TCB crates (`35/35` Dual-Verify, `0` divergences), and zero-heap `#[value]` `RangeIter`/`SliceIter`/`Slice` + full `std/str.sn` & `std/float.sn` v9.0 APIs — all in **`2.30 MiB` (`2,407,936 B`)**, **`1,442 fns | smt=0`**, **10/10 Strict Security Audit PASS**.

### ✨ Previous Highlights (`v9.0.0` — 5 MiB Frontier)
- **Value Semantics, Zero-Heap Containers & 8× Capacity**: Expanded internal compiler tables 8×, added `stack_alloc` + `__ptr_cast`, multi-field value `struct`s, tagged-union value `enum`s, and contiguous value-stride `Vec<T>` / `ValOption<T>` / `ValResult<T, E>`.
- **First-Class Tuples & Pattern Matching 2.0 (`selfhost/snc_pat_tup.sn`)**: Multi-element tuples `(T1, T2, ...)` with `.0`/`.1` indexing, destructuring `let (a, b) = ...`, OR-patterns `A | B`, inclusive/exclusive range patterns `1..=5`, match guards `if cond`, nested destructuring, and strict `E83` exhaustiveness checking.
- **Default Trait Methods, Operator Overloading, `Display` & `Iterator` (`selfhost/snc_op_iter.sn`)**: Trait default implementations, `Add`/`Sub`/`Mul`/`Div`/`Eq`/`Ord`/`Display` overloading (`f"{obj}"`), and zero-overhead `Iterator` (`for x in iter` + `.map`/`.filter`/`.fold`/`.take`/`.sum`).
- **64-Capture `FnMut` Closures & First-Class `String`/`str` (`selfhost/snc_clos_str.sn`)**: Unlimited closure captures (up to 64 bindings with mutable `FnMut` state) and ergonomic `String` methods (`push`, `concat`, `slice`, `split`, `trim`, `contains`, `replace`, `len`).
- **Unified HIR & Multi-Arch Layout Optimization (`selfhost/snc_packed.sn`, `snc_ssa.sn`, `snc_arm64.sn`, `snc_wasm.sn`)**: Expression-valued `if`/`match` + nested `f"..."`, `#[packed]` structs, `size_of`/`align_of`/`packed_size_of`, and x64/ARM64/WASM layout optimizations.
- **Zero-Shell Parallel CLI (`-j N`) & `b7` Function-Level SMT Cache (`selfhost/snc_inc_par.sn`)**: Native Windows `CreateProcessW` and POSIX `fork+execvp` worker pools (ZERO shell invocation) with deterministic `0..N-1` log replay + PID/ASLR-salted temp paths, plus function-granular SHA-256 verification cache (`snc verify --incremental`).
- **SMT 2.0, Native DWARF v5 / MSF 7.0 PDB, `snc lint` & Workspace LSP 3.0 (`snc_verify_smt.sn`, `snc_dwarf_pdb.sn`, `snc_fmt.sn`, `snc_lint.sn`, `snc_lsp.sn`)**: 128-edge 5-hop Difference Graph + Octagon sum constraints (`x + y <= c`) + automatic 2-pass loop-invariant inference + proof-guided BCE; DWARF v5 (`DW_TAG_structure_type`/`DW_OP_fbreg`), MSF 7.0 PDB (`TPI`/`S_REGREL32`), and CodeView v2; `snc fmt` top-level `use` sorting/dedup & `snc lint` (`L01`–`L05`, `--fix`, `--json`, `--deny-warnings`); Workspace LSP 3.0 (`signatureHelp`, `semanticTokens/full`, 64-doc sibling `use` auto-indexer, executable `WorkspaceEdit` Quick Fixes) — all in **`2.18 MiB` (`2,289,152 B`)**, **`1,372 fns | smt=0`**, **10/10 Strict Security Audit PASS**.

### ✨ Previous Highlights (`v8.0.0 Final LTS`)
- **Track A — Final Gap Closure**:
  - **Binary Size Relief (`-251 KB` net even after all v8.0 features!)**: Linear-scan spill-slot coloring + caller-size/cold-path inline budget cut `snc.exe` from `2,179,072 B` to **`1,927,680 B` (`1.84 MiB`)** and ARM64 binaries by **`-406 KB`** with `0` O3 fallbacks.
  - **ARM64 & x64 SSA Non-Entry `let own` RAII (`E129` Eliminated)**: Entry-block NULL-hoisting + NULL-guarded custom `Drop` on all CFG exits (`return`/`break`/`continue`/block-end) across x64, ARM64 Linux/macOS, and VM (`--leak-fail` 0 leaks).
  - **Zero-Shell Native POSIX HTTPS (`std/https_posix.sn`)**: Eliminated `proc_run("curl ...")` and `/tmp` scratch files — pure in-memory `libcurl` + POSIX `fmemopen` FFI (`effects { ffi, mem }`), fail-closed TLS 1.2+, HTTPS-only redirect pinning.
  - **Browser WASM Playground `v8.0` Parity (`458,608 B`, 0 external crates)**: Full `E102`/`E103`/`E104`, `f"..."` interpolation (`E82`/`E81` Secret/Tainted enforced), and generalized `if let`/`while let` parity.
- **Track B — Final 4 High-Impact Features**:
  - **`f"..."` String Interpolation & Generalized `if let`/`while let`**: Type-aware `{expr}` with `:s`/`:d`/`:x`/`:b`/`:f`/`:.N` + `{{`/`}}`, 0-leak RAII, `Secret<T>` blocked via `E82` across AOT/VM/WASM, plus arbitrary/generic `Enum::Variant(...)` `if let`/`else if let`/`while let`.
  - **Generic Standard Collections (`Vec<T>`, `Map<K, V>`, `Option<T>`, `Result<T, E>`)**: Zero-boxing `slot_get::<T>`/`slot_set::<T>`, `impl Enum` dot methods, 100% backward compatible with `vec_*`/`map_*`/`opt_*`/`res_*` and `0 B` unused bloat.
  - **Official Code Formatter (`snc fmt` + LSP `textDocument/formatting`)**: Deterministic, idempotent (`fmt(fmt(x)) == fmt(x)`), comment/generic/lifetime-preserving fail-closed formatter (`--check`, `--write`, `--stdout`) wired into VS Code / Open VSX (`Shift+Alt+F`).
  - **Ultra-Lightweight Native Container (`std.container` + `snc box`)**: Zero-Docker native isolation — Linux `fork`+`unshare`+`setrlimit`+`PR_SET_NO_NEW_PRIVS`+`seccomp-bpf`+`execve` (0-shell), Windows `CreateJobObjectW` (`JOB_MEMORY`, `ACTIVE_PROCESS`, `PROCESS_TIME`, `KILL_ON_CLOSE`, atomic `TerminateJobObject` timeout kill), and cross-OS deterministic VM sandbox (`snc box run --vm`) with strict fail-closed `--strict-isolate`.

### ✨ Previous Highlights (`v7.0.0` Track C)
- **Track C-1 — Language & Type System Completeness**: Multi-pass Generics v2 with transitive monomorphization, call-site type inference, generic `struct`/`enum`/`impl` + `where` bounds (`E102`), explicit lifetime `'a` outlives/borrow checker (`E103`), strict trait signature/effect contract validation (`E84`/`E104`/`E47`), and **0-Leak Static Type-Tag `dyn Trait`** (`[data_ptr, tag_id]`, 0B heap vtable, up to 8 mixed `i64`/`f64`/struct args, RAII `let own` + `dyn_free` 0B leak across Win64/Linux/ARM64/macOS/WASM/VM).
- **Track C-2 — 68 Stdlib Modules, Cross-Platform Real-Time Audio & Native GUI/SVG**: 4 new zero-bloat stdlib modules — `std.regex` (0-dep Thompson/Pike NFA $O(nm)$ ReDoS-proof with captures & `regex_replace_all`), `std.time` (monotonic/UTC/Hinnant Gregorian/ISO-8601), `std.fs_ext` (traversal-safe `fs_safe_join`, `stat`/`mkdir_all`/`list_dir`/`copy_file`/`remove_all`), `std.sqlite` (dynamic Win32/Linux/macOS SQLite3 + `Tainted` SQLi guard + `#[derive(SqlRow)]`); unified lock-free `std.audio` stream I/O (WASAPI / CoreAudio / ALSA + headless ring); Linux Wayland/X11 + FreeType, macOS Cocoa + CoreText, CSS `rgb()`/`rgba()`/`hsl()`/`hsla()`, inline `<svg>` (`<rect>`/`<circle>`/`<line>`/`<path>` Bézier), and mouse-wheel routing.
- **Track C-3 — Rust Reference Micro-TCB v7.0 Sync & Dual-Verifier CI**: All 0-dep Rust reference crates (`sn-syntax`, `sn-mir` v2, `sn-typeck` + `SN-SECRET-002`, `sn-verify` `prove`/`#[total]`/`decreases`/`unsafe`, `sn-core` 352 lines `<= 500`, `sn-cli`, `sn-native`, `sn-wasm`) synchronized to v7.0, bridged directly via `snc verify --emit-snmir <out.snmir>` SHA-256 integrity seal and enforced by `scripts/dual_verify.py` (35 cases + tamper check + 4 stdlib modules, 0 divergences).

### ✨ Previous Highlights (`v6.4`)
- **4-Target Native Self-Hosting (incl. Real Apple Silicon Fixed Point)**: `snc` now natively self-hosts across **Windows x86-64 (`snc.exe`)**, **Linux x86-64 (`snc-linux-x86_64`)**, **Linux ARM64 (`snc-linux-aarch64`)**, and **macOS Apple Silicon (`snc-darwin-aarch64`, 14-Cmd 16KB `__DATA`+`__bss` Mach-O with multi-page SHA-256 Ad-Hoc CodeDirectory, verified bit-identical Stage2==Stage3 on `macos-latest`)**.
- **Track A Security & Silent-Bug Closure**: Unified `Secret<T>`/`Tainted<T>` argument & assignment fastpath checks (`E81`/`E82`), `&Secret<T>` tag preservation, `b6` incremental cache key inclusion of `--forbid-unsafe`/`--debug`, `island`/`provide`/`scope` RAII unwinding on `break`/`continue`, explicit lexer errors (`E11`/`E12`), `sn-sec` Mach-O W^X/PIE/`LC_CODE_SIGNATURE` & PE ASLR/DEP checks, Fail-Closed POSIX `/dev/urandom` CSPRNG (`rng_os_u64_strict`), top-level `type Alias = T;`, extended `?` (`return e?;`/`x = e?;`/`e?;` + `E74` on unsupported positions), `&arr[i]`/`&s.a.b` address-of, clean LSP JSON-RPC `stdout`, `elf64-dyn` `PT_GNU_RELRO`, and `elf64-so` `extern "C"` GOT/RELA patching.
- **Track B WASM · Playground · Debug · `std/` Expansion**: WASM Import Section (`extern "wasm"`), `funcref` Table/Elem + `fn_addr`/`call_indirect`, array literals/indexing, `impl` methods, always-initialized heap metadata, and typed WIT/ESM bindgen (`--emit-wit`); Browser WASM Playground (`423.7 KiB <= 460 KiB`) parity with `for ..`/`..=`, `const fn`/`const_table`, `mem_freeze_ro` (trap 115), `&x`/`*p`, 1-shot Algebraic Effects, and static `E48`/`E79`; DWARF v5 SLEB128 line program + `.cv.json` + MSF 7.00 BlockMap `.pdb` + DAP `initialized`/`stopped` events, 64 breakpoints, `next` step-over, and live local `evaluate`; `std/effects` (`fiber_sched_step`/`fiber_sched_run`), `std/sync` (`mutex_lock_wait`/`sync_wait_on_addr`/`sync_yield`), and `std/net` (Linux `getaddrinfo` DNS + macOS `libSystem.B.dylib` BSD sockets).

### ✨ What's New in `v6.3` (Architecture & Security Hardening — Frozen Island RO-Guard, Unified VM Security, Container Info-Flow, Algebraic Effects v2 & ARM64 PIE)
- **Frozen Island Read-Only Guard & Unified VM Security (`selfhost/snc_own.sn`, `snc_vm.sn`, `std/island.sn`)**: Statically blocks writes (`mem_set_*`, `atomic_*`, `*p=`) to pre-freeze island pointers & aliases (`E91`), while `mem_freeze_ro` transitions VM memory chunks to `READONLY_FROZEN` trapping mutations with `E_VM_READONLY_WRITE (115)` (zero-cost no-op in AOT/WASM/ARM64). Unified `vm_build_or_load_pol` runs strict SMT, `--forbid-unsafe`, `--require-unsafe-blocks`, and `Secret`/`Tainted` constant-time checks across both `--vm` and `--sandbox` with policy-salted `.snb` caches, plus an FFI return-pointer whitelist rejecting forged integer pointers (`E_VM_OOB 109`).
- **Container Information-Flow Tracking (`selfhost/snc_lang_ext.sn`, `snc_self.sn`, `snc_vm.sn`)**: Prevents `Secret<T>` and `Tainted<T>` laundering across struct fields, arrays, raw buffers (`mem_set_*` → `mem_get_*`), closure captures, `dll_call2..12` / `dll_call_f64_1..4` / `extern "C"`, and WASM/ARM64 compilation targets.
- **Algebraic Effects v2, ARM64 ELF64 `ET_DYN` PIE & `sn-sec` v6.3 (`snc_effects.sn`, `snc_arm64.sn`, `snc_island.sn`, `snc_dx.sn`, `tools/sn_sec/`)**: Expanded Algebraic Effects to 16 params / 8 perform args (`E98` overflow check), preserved `f64`/`Secret`/`Tainted` types in state frames, enabled 0-leak 1-shot expression-position `resume(k, v)`, and added `fiber_sched_free`; upgraded Linux ARM64 output to **`ET_DYN` PIE** with ±4 GiB `ADRP+ADD`, dynamic 64KB-aligned `.bss`, and `impl` methods; tightened `@fbip` (`E94`), `defer` LIFO ownership verification, and user-module `--require-unsafe-blocks`; expanded `sn-sec` (`50.5 KiB`) to 18 SARIF 2.1.0 rules including ARM64 PIE and `.snb` bytecode verification (`SN-SEC-304`/`SN-SEC-305`) — **all within the `2,180,000 B` ratchet (`2,176,512 B`, `1,067 fns | smt=0`, 3-Stage SHA-256 bit-identical)**.

### ✨ What's New in `v6.2` (Blood × Rattle Frontier Upgrade — Resumable Algebraic Effects, `const fn` CTFE, `quick-specialize`, ARM64 NEON SLP & WASM SIMD128)
- **Resumable First-Class Algebraic Effects (`selfhost/snc_effects.sn`, `std/effects.sn`, `E97`–`E99`)**: Full stackless state-machine lowering for `effect`, `eff fn`, `perform E::op(...)`, `handle { ... } with { ... }`, 1-shot zero-alloc `resume(k, val)`, early `abort(val)` with 0-leak cleanup, nested `eff fn` bubbling, explicit multi-shot `resume_clone(k, val)` backtracking, and zero-`ffi` user-level cooperative fibers (`eff_step`/`eff_free`/`eff_clone`/`eff_arg`/`eff_result`) — works across x86-64, ARM64, WASM, `--vm`, and `--sandbox --leak-fail`, guarded statically by `E97` (unhandled effect), `E98` (borrow across `perform`), and `E99` (linear `k` double `resume`).
- **Built-In `snc_vm` `const fn` CTFE & `quick-specialize` (`selfhost/snc_ctfe.sn`, `snc_vm.sn`, `E100`–`E101`)**: Evaluates pure `const fn`, scalar `const X = expr;`, and `const TABLE: [i64|f64; N] = const_table(N, f);` inside a capability-sealed `effects { mem }` bytecode sandbox (`max_steps = 2M`, `max_mem = 4 MiB`, `E100` impure / `E101` trap/limit), baking LUTs directly into 8B-aligned `.rodata` and WASM Data Section (ID 11) with zero runtime initialization; `quick-specialize` specializes hot higher-order `fn_addr(g)` call sites into direct calls (`F__qspec_<id>`, max 32/module) enabling full SSA inlining and achieving **`8.75×` measured speedup** (`140ms → 16ms`).
- **ARM64 NEON `f64x2` SLP & WASM `SIMD128 f64x2` Symmetry (`snc_arm64.sn`, `snc_wasm.sn`, `snc_simd.sn`, `snc_ssa.sn`)**: Extended `ssa_pass_slp_f64` (`max_w = 2`) to ARM64 Linux/macOS (`FSQRT.2D`/`FMUL.2D`/`FDIV.2D` + loop-priority register allocation — verified `5× FSQRT.2D/FMUL.2D/FDIV.2D` + `100× FMADD/FMSUB` on `n-body`), added WASM Data Section (ID 11) and `SIMD128 f64x2` (`0xFD` `f64x2.add/sub/mul/div/sqrt`, verified live on Bun WebAssembly), and added symmetric `simd_f64x2_*` across x64 (0-VEX SSE2), ARM64, WASM, and VM — **all within `+21.0 KB` total (`2,103,808 B <= 2,180,000 B`, 1M-token lexer, 3-Stage SHA-256 bit-identical, 15/15 ABBA wins vs Rust `-O3` on both `fannkuch-redux` and `n-body`)**.

### ✨ What's New in `v6.1` (Zero-Bloat Compiler Speed Upgrade — Beating Rust `-O3` on Both `fannkuch-redux` & `n-body`)
- **Top-Pipelined 2/4-Wide `f64` SLP Vectorization & Live-Range Cloning (`snc_ssa_opt.sn`, `snc_autovec.sn`)**: Co-schedules independent `sqrt`/`div`/`x*sqrt(x)` chains back-to-back as 256-bit AVX1 (`vsqrtpd`/`vmulpd`/`vdivpd`, 4-wide) with pure 0-VEX SSE2 2-wide fallback (`sqrtpd`/`mulpd`/`divpd`), and clones multi-use `FADD/FSUB` producers to split live ranges and eliminate XMM spills.
- **Multi-Block SESE Small Unroll, Loop Peeling & Reverse IV (`snc_ssa_opt.sn`, `snc_autovec.sn`)**: Unrolls small nested loops (`trip <= 8`), coalesces single-predecessor chains, eliminates dead self-stores, peels hot inner runtime-bound loops (`iv_init == 0`), strength-reduces reverse induction variables (`hi_phi -= 1`), and emits straight-line alternating-XMM 128-bit copy/zero-fill (Pattern `7-fast`, 0 CPUID/vzeroupper) with static no-alias proofs (`av_proven_noalias`).
- **Remaining-Span Linear Scan Spiller, XMM Remat Folding & Zero-Bloat Compaction (`snc_regalloc.sn`, `snc_ssa.sn`, `snc_self.sn`)**: Fixed remaining-span spill heuristics (`max(li_end - cur_s, 1)`), added XMM rematerialization memory-operand folding, hot-aware inlining (`depth == 0: 24` / loop `96`), short backward `rel8` jumps, and 32-bit zero-extending `setcc`/`xor`/`movzx` encodings — **shrinking `snc.exe` by `-81.4 KB` (`2,163,712 B → 2,082,304 B`)** while maintaining 3-Stage SHA-256 bit-identity, `0` O3 TV fallbacks, and `0` SSE2 VEX bytes.

### ✨ What's New in `v5.5.0` & `v5.4.0`
- **Full AOT + VM Parity & Deterministic Testing (`snc_vm.sn`, `snc_cli.sn`, `snc_tcb_kernel.sn`, `std/prop.sn`)**: `snc test --vm` now auto-discovers and executes `fn prop_*` property tests with SplitMix64 shrinking (`prop_i64`/`prop_bytes`/`prop_cegar_hint`), `--seed`/`--cases`/`--replay`, per-file `.snc_cache/test_b5_<hash>.cache` incremental caching, deterministic `--mock-time <ms>` clock bridging, and concrete JSON `smtWitness` counterexamples in `--emit-verdict`.
- **RAII `provide` Mocking, Structured Concurrency `scope` & Declarative `#[derive]` (`snc_island.sn`, `snc_async.sn`, `snc_macro.sn`, `std/provide.sn`, `std/async_rt.sn`)**: Scoped zero-global-state mocking (`MemFs`, `MockClockAt`, `HttpLoopback` GET/POST & live hook), non-blocking `.await` for `race`/`timeout` inside `async fn`, early-return-safe RAII `scope sc { ... }`, single-tick `rt_tick`, and `#[derive(Json, Cli, SqlRow)]` supporting `i64`/`f64`/`bool`/`str` fields.
- **Complete 8-System Algebra, OCP MX SNN & Real-Time STDP Stream (`std/algebra.sn`, `std/snn_mx.sn`, `std/snn_stream.sn`, `std/snn_jev.sn`, `std/snn_md.sn`)**: Added `DualQ16` autodiff, `IvQ16` intervals, and `GF(2^8)` alongside projective rationals, `CxQ16`, `Z_n`, tropical Min-Plus, and `p`-adic ultrametrics; 16 ns/sample Zero-MAC STDP anomaly detection with binary FNV-64 & text causal persistence; SNN v5.0 / MDW v2 0-Copy SNJV v2 + RFC 8032 Ed25519; SEC-01..SEC-09 hardening & Fail-Closed installer checksums (`941 fns | smt=0 | 2.01 MB`).

### ✨ What's New in `v5.3.1` & `v5.3.0`
- **Production Bytecode VM Interpreter & `#[cfg(vm|aot)]` (`snc_vm.sn`, `snc_cfg.sn`, `snc_dap.sn`)**: Upgraded `--vm` to a production engine with unlimited default steps, 512 MB default cap, O(1) MRU + open-addressing hash heap slot recycling & dynamic growth (up to 1M live objects), O(1) tail-call optimization (`OP_TAIL_CALL`), lexical capture closures (`OP_CALL_CLOSURE`), tagged `fn_addr` callbacks, `extern "C"` FFI (`OP_CALL_EXT`), native SIMD intrinsics, `.snb` bytecode cache, and `#[cfg(vm)]` / `#[cfg(aot)]` / `#[cfg(engine = "vm"|"aot")]` conditional compilation — verified **49 / 49 (100%)** across all VM-compatible tests and **500 / 500** in 5-mode differential fuzzing (`-O0`/`-O1`/`avx2`/`sse2`/`--vm`).
- **OWN-ISLAND 5-Tier Hybrid Memory (`std/island.sn`, `snc_island.sn`, `E90`–`E95`)**: Static FBIP (`@fbip`), SSA inline bump-allocated Owned Islands, Headerless Side-Bitmap Micro-GC & Heterogeneous GC Domain (`effects { gc }`), and lock-free zero-copy Frozen Islands (`freeze()`).
- **Pure-VEX · FMA3 · `--cpu sse2` & Benchmarks Game**: Achieved 2.00× speedup on `n-body` (`211.9 ms`, `6.5 KB` native PE32+ output), `SSE2_VEX_INSTR_COUNT = 0` audit with bit-exact Dekker FMA fallback, 48kHz zero-alloc SNN audio DSP (`< 50 µs/block`), and 12-module Zero-WebView HTML/CSS UI + `packages/synapse-dsp-ui`.
- **Supply-Chain Installer Hardening & Official Portal**: Added `SHA256SUMS.txt` auto-verification to `install.ps1` (with automatic SSE2 fallback) & `install.sh`, updated Scoop/WinGet/npm/`editors/vscode-synapse`, and launched the official site & 24-guide bilingual docs portal at [**sn.minseok.online**](https://sn.minseok.online).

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

## 📊 Verified 8-Language & VM Benchmarks

Same-machine Windows x86-64 verification (5-run median; bit-identical output checksums across all 8 languages):

### 1. Benchmarks Game — 8-Language Head-to-Head (`--release`)

| Language / Runtime | `binary-trees` (N=18) | `fannkuch-redux` (N=10) | `n-body` (5M steps) | Binary Size | Build Time |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Synapse (`snc --release`, v6.1)** | **282.3 ms** (#2 · OWN-ISLAND) | **147.7 ms** (#1 · min 138.5 ms) | **170.5 ms** (#1 · min 160.7 ms) | **5.6 – 8.7 KB** | **0 – 16 ms** |
| Rust (`rustc -C opt-level=3`) | 334.8 ms (#3 · Arena) | 157.7 ms (#2 · min 146.9 ms) | 182.5 ms (#2 · min 174.5 ms) | 133 – 137 KB | 226 – 430 ms |
| C (`gcc -O3 -march=native`) | 130.6 ms (#1 · Arena) | 180.4 ms (#4) | 211.7 ms (#3 · min 203.7 ms) | 64 – 67 KB | 245 – 314 ms |
| Go `1.25` | 1,872.7 ms (#7 · GC) | 175.6 ms (#3) | 298.5 ms (#4) | 2,288 KB | 526 – 610 ms |
| Java `21` (HotSpot JIT) | 519.9 ms (#4) | 400.1 ms (#7) | 388.3 ms (#5) | JIT | — |
| Bun `1.4` (JSC JIT) | 575.8 ms (#5) | 267.9 ms (#5) | 446.5 ms (#6) | JIT | — |
| Node.js `24` (V8 JIT) | 812.7 ms (#6) | 269.3 ms (#6) | 669.1 ms (#7) | JIT | — |
| Python `3.14` (CPython) | 9,769.8 ms (#8) | 10,157.3 ms (#8) | 48,061.5 ms (#8) | Interpreter | — |

> Checksums (bit-exact across all languages): `binary-trees` `1048575 | 66759344 | 524287`, `fannkuch-redux` `73196 | 38`, `n-body` `-169075163 | -169083133`.  
> `fannkuch-redux` & `n-body` head-to-head vs Rust `-O3` / GCC `-O3 -march=native` verified via **15-round ABBA interleaved shootout (30 samples each)** on Windows x86-64 (Ryzen 7 9700X): Synapse beats **Rust `-O3`** on `fannkuch-redux` (`-9.92 ms`, `+6.29%` faster, `14/15` paired wins, `23.5×` smaller), beats **Rust `-O3`** on `n-body` (`-12.00 ms`, `+6.58%` faster, `13/15` paired wins, `15.8×` smaller), beats **GCC `-O3 -march=native`** on `n-body` (`-45.56 ms`, `+21.52%` faster, `10/10` paired wins), and beats **Rust `-O3` Arena** on `binary-trees` (`1.19×` faster, `16×` smaller) — using 100% general-purpose compiler passes with `0` O3 TV fallbacks and `0-VEX` `--cpu sse2` bit-exact fallback.

### 2. Production Bytecode VM (`--vm`) vs CPython & JITs

Same 4-kernel suite (`2M loop + 500K array R/W + fib(25) + 500K tail sum`, bit-exact checksum `1999999000000 / 374999750000 / 75025 / 125000250000`):

| Engine | Median Time | Min Time | Notes |
| :--- | :---: | :---: | :--- |
| **Synapse AOT (`--release`)** | **19.0 ms** | 18.7 ms | Native PE32+ (`5.5 KB`) |
| Node.js `24` (V8 JIT) | 28.5 ms | — | JIT compiled |
| Bun `1.4` (JSC JIT) | 47.5 ms | — | JIT compiled |
| **Synapse Production VM (`--vm`)** | **186.8 ms** | **184.5 ms** | **0-JIT bytecode VM + superinstructions + MRU guard (`1.63×` faster than CPython 3.14)** |
| Python `3.14` (CPython) | 304.8 ms | 299.1 ms | C bytecode interpreter |

### 3. Compiler Footprint & Micro-Benchmarks vs `rustc -C opt-level=3`

| Workload | **Synapse (`snc --release`)** | Rust (`rustc -C opt-level=3`) | Notes |
| :--- | :---: | :---: | :--- |
| **`bench_tight_loop(200M)`** | **15.5 ms** (AVX2 8-lane AutoVec) | 30.3 ms | **2.0× faster** |
| **`fib(38)`** | **93.0 ms** (2-level leaf inline) | 92.9 ms | **Tied (1.00×)** |
| **`bench_cgo_loop(100M, 7)`** | **94.0 ms** (Reg-resident Magic Mul) | 118.8 ms | **1.26× faster** |
| **Self-Compile (`snc_self.sn --release`)** | **610 – 656 ms** (`2,082,304 B` / `1.99 MiB`) | — | **Stage2 == Stage3 SHA-256 fixed point · `1,000 fns`, `0` TV fallbacks** |
| **SNN (`16→16→4, T=8`, 10k)** | **94 ms** (`9.4 µs`/infer, **106k/s**) | — | **Zero-alloc 48kHz audio callback** |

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

# WebAssembly 1.0 + SIMD128 (.wasm) + optional WIT/JS glue (--emit-wit)
snc build mod.sn --target wasm --emit-wit -o mod.wasm

# Portable Bytecode (.snb) for instant VM execution
snc build app.sn --target bytecode -o app.snb
```

---

## 💻 CLI Reference

| Command | Description |
| :--- | :--- |
| `snc init [dir]` | Scaffold `synapse.toml` and starter `src/main.sn` |
| `snc build <in.sn> [--release] [--incremental] [--lto] [--trace <f.json>] [--hardened] [--fuel <N>] [--icon <f.ico>] [--target <t>] [--debug] [-j N] [-o <out>]` | Build native PE32+/ELF64/ARM64/Mach-O/WASM/bytecode with `b6:`/`b7:` SHA-256 incremental cache & full DWARF v5 / MSF 7.0 PDB / CodeView v2 debug info |
| `snc check <in.sn...> [--strict] [--json] [--no-cache] [-j N]` | Parallel zero-shell incremental type, effect & Ownership v2 checker with AI Fix-It JSON |
| `snc verify <in.sn> [--strict] [--forbid-unsafe] [--incremental]` | Strict Micro-TCB audit (0-unsafe, SMT 2.0 Octagon + auto loop-invariant inference, `b7` per-function cache) |
| `snc lint <in.sn...> [--fix] [--json] [--deny-warnings]` | Official static linter (`L01`–`L05`: unused var, unnecessary `mut`, unreachable code, dup import, empty block) with fail-closed `--fix` |
| `snc fmt <in.sn...> [--check] [--write] [--stdout]` | Deterministic idempotent formatter with contiguous top-level `use` sorting & deduplication |
| `snc box <check\|run> [file.sn] [--vm] [--mem N] [--cpu N] [--strict-isolate]` | Ultra-lightweight native container isolation (Linux namespaces/seccomp-bpf, Windows Job Objects, cross-OS VM sandbox) |
| `snc run <in.sn> [--vm] [--sandbox] [--leak-fail] [--json]` | Run natively or inside the generational memory-guarded bytecode VM |
| `snc test <test.sn...> [--vm] [--sandbox] [--leak-fail] [-j N]` | Auto-discover and run `pub fn test_*()` suites with zero-shell `-j N` parallel execution |
| `snc eval "<expr>" [--json] [--sandbox]` / `snc repl` / `snc vm-rpc` | Immediate expression eval, interactive REPL, and persistent NDJSON AI/MCP worker |
| `snc pkg <search\|publish\|install\|list\|add\|sync\|lock\|verify\|resolve\|keygen\|sign-pk\|verify-pk>` | Central Registry client + lockfiles + **0-Dep RFC 8032 Ed25519** signing (`advapi32` / `/dev/urandom` CSPRNG) |
| `snc lsp` | 0-Dep stdio JSON-RPC 2.0 **LSP 3.0** server (diagnostics, hover, definition, sibling-indexed cross-file `references`/`rename`, `signatureHelp`, `semanticTokens/full`, `inlayHint`, executable `WorkspaceEdit` Quick Fixes, `formatting`, completion) |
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
