# ⚡ Synapse Lang (`snc`) v4.2.0

> **100% Pure `.sn` Self-Hosting Optimizing Compiler (`SSA-O3` + `CGO` + `AVX2/NEON` + `RFC 8032 Ed25519` + `LSP 3.0` + `VM-Backed DAP`) — 0% Cargo / Rust / LLVM / MSVC Dependency**  
> 🌐 **Language / 언어**: **English (Global)** | [한국어 (Korean)](./README.ko.md)  
> **Latest Release**: [v4.2.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v4.2.0) | **Language Spec**: [SPEC.md](./SPEC.md)

`Synapse Lang` is a zero-dependency, self-hosting systems programming language that combines **Zero-Lifetime Ownership v2** (`let own`, RAII Auto-Drop, Field Split-Borrow, O(1) `region` Bump Arena), first-class **Effects & Contracts (`requires`/`ensures`/`effects`)**, **SSA-O3 + Contract-Guided Optimization (CGO)**, and **cryptographic supply-chain signing (0-Dep RFC 8032 Ed25519)**.  
A single `snc.exe` binary compiles directly to **Windows x86-64 PE32+ (`.exe`/`.dll`)**, **Linux x86-64 ELF64 (static PIE & dynamic `.so`)**, **Linux AArch64 ELF64 + NEON**, **macOS Apple Silicon Mach-O 64 (`LC_UUID`/`LC_BUILD_VERSION`/Ad-Hoc SHA-256)**, **WebAssembly 1.0 + SIMD128 (`.wasm`)**, and **`.snb` bytecode** for instant VM execution.

---

## 🚀 Quick Start

### 1. Single Binary Download
Download `snc.exe` (`2,380,800 B`) from [v4.2.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v4.2.0) and place it in `bin/snc.exe` (or on your `PATH`). No Cargo, Rust, LLVM, or MSVC toolchain is required.

```powershell
# Verify SHA-256 checksum (v4.2.0 3-Stage Fixed Point)
Get-FileHash .\bin\snc.exe -Algorithm SHA256
# Expected: 460D72327B1FC6F584C7EFD3A153D9A8BC53D67433B9DB977A7C0EF8CED18448
```

### 2. Initialize, Verify, Build & Run
```powershell
.\bin\snc.exe init my_app
cd my_app

# Strict Micro-TCB verification (zero unsafe, SMT contract + Ownership v2 + Effect checks)
..\bin\snc.exe verify src\main.sn --strict --forbid-unsafe

# Instant bytecode VM run or native release build
..\bin\snc.exe run src\main.sn --vm --sandbox --leak-fail
..\bin\snc.exe build src\main.sn --release --incremental -o out\my_app.exe
```

---

## 📊 Verified Benchmarks vs `rustc -C opt-level=3`

Same-machine Windows x86-64 verification on [`examples/bench_vs_rust.sn`](./examples/bench_vs_rust.sn) (all 4 checksums bit-identical):

| Workload | Synapse `v4.1.0` | **Synapse `v4.2.0` (`--release`)** | Rust (`rustc -C opt-level=3`) | Result |
| :--- | :---: | :---: | :---: | :---: |
| **`bench_tight_loop(200M)`** | 62 ms | **16 ms** (AVX2 8-lane) | 32 ms | **2.00× faster** |
| **`fib(38)`** | 94 ms | **93 ms** (Frameless TRE) | 96 ms | **1.03× faster** |
| **`bench_cgo_loop(100M, 7)`** | 422 ms | **110 ms** (CGO + Magic Mul) | 124 ms | **1.13× faster** |
| **`tail_sum(100M)`** | 0 ms | **0 ms** (SCEV / TCO) | 0 ms | **Tied** |
| **Total (Best of 3 runs)** | 589.2 ms | **241.5 ms** | 268.0 ms | **1.11× faster overall** |
| **Compile Time (`bench_vs_rust.sn`)** | 15 ms | **< 16 ms** (`5,632 B` PE32+) | ~1,000 ms | **> 60× faster** |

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
| `snc build <in.sn> [--release] [--incremental] [--lto] [--target <t>] [--debug] [-o <out>]` | Build native PE32+/ELF64/ARM64/Mach-O/WASM/bytecode with dual-hash `b2:` Opaque incremental cache |
| `snc check <in.sn> [--strict] [--json] [--no-cache]` | Fast incremental type, effect & Ownership v2 checker with AI Fix-It JSON |
| `snc verify <in.sn> [--strict] [--forbid-unsafe]` | Strict Micro-TCB audit (0-unsafe enforcement, SMT relational contracts, effect isolation) |
| `snc run <in.sn> [--vm] [--sandbox] [--leak-fail] [--json]` | Run natively or inside the generational memory-guarded bytecode VM |
| `snc test <test.sn> [--vm] [--sandbox] [--leak-fail]` | Auto-discover and run `pub fn test_*()` suites |
| `snc eval "<expr>" [--json] [--sandbox]` / `snc repl` / `snc vm-rpc` | Immediate expression eval, interactive REPL, and persistent NDJSON AI/MCP worker |
| `snc pkg <list\|add\|sync\|lock\|verify\|resolve\|keygen\|sign-pk\|verify-pk>` | Dependency lockfiles + **0-Dep RFC 8032 Ed25519** asymmetric signing (`advapi32` / `/dev/urandom` CSPRNG) |
| `snc lsp` | 0-Dep stdio JSON-RPC 2.0 **LSP 3.0** server (diagnostics, hover, definition, references, **real `rename`**, **type-inferred `inlayHint`**, **diagnostic-aware `codeAction`**, completion) |
| `snc dap` | 0-Dep stdio JSON-RPC **DAP** server backed by `snc_vm` (`launch` execution, `stackTrace`, `variables`, `next`/`stepIn`, live **`evaluate`**) |
| `snc cimport` / `rsimport` / `cppimport` / `bindgen` | Zero-overhead C / Rust (`catch_unwind`) / C++ (`try/catch`) / Tauri v2 binding generators |
| `snc evolve` / `snc snn` | Time-series self-evolution ledger & deterministic Q16.16 LIF+STDP SNN test predictor |
| `snc hash <file>` / `snc trace <dbg> <rva>` / `snc bootstrap` / `snc clean` | FIPS 180-4 SHA-256, crash RVA symbolizer, 3-stage fixed-point bootstrap, cache cleanup |

---

## 🔐 Key Architecture Highlights (v4.0 – v4.2)

- **SSA-O3 & Contract-Guided Optimization (`snc_ssa`, `snc_ssa_opt`, `snc_regalloc`, `snc_autovec`)**:
  - Braun-et-al. Mem2Reg SSA, SCCP, GVN, LICM, If-Conversion (`cmov`), Linear-Scan Register Allocation (12 GPR + 14 XMM), VEX 3-operand `f64`, TCO, Leaf Frameless / Early-Exit Shrink-Wrap.
  - **CGO Non-Negative Range Proof**: Automatically proves `0 <= iv < lim` in loop bodies to eliminate `abs`/`clamp` guards and lower `/ 2^k` and `% 2^k` to `shr`/`and`.
  - **Loop-Invariant Magic Multiplication**: Hoists `floor(2^64 / d) + 1` once into the preheader to replace 20-cycle `idiv` with 3-cycle `mul` (with runtime safety guard).
  - **AVX2 / FMA3 & AArch64 NEON Auto-Vectorization**: Automatic 256-bit `vpaddq`/`vaddpd`/`vfmadd231pd`/induction-XOR reduction with CPUID runtime fallback, plus AArch64 `X19..X28` register residency and NEON `ADD V0.2D, V0.2D, V1.2D`.
- **0-Dep Cryptographic Supply Chain (`snc_ed25519.sn`, `snc_pkg_lock.sn`)**:
  - Pure `.sn` FIPS 180-4 SHA-512 + TweetNaCl 16×16-bit $GF(2^{255}-19)$ RFC 8032 Ed25519 verified bit-exact against official RFC 8032 Test Vectors #2 and #3.
- **Modern Ergonomic Language Features (`snc_generics.sn`, `snc_traits.sn`, `snc_macro.sn`, `snc_async.sn`)**:
  - Full Generic Monomorphization (`struct Box<T>`, `fn id::<T>`), Trait 2.0 (`dyn Trait` vtables, associated types, `where` bounds), hygienic `macro_rules!`, `?`, `if let`, `while let`, and first-class multi-statement `let v [: f64] = if ... else if ... else ...;` expressions.
- **3-Stage Bit-Identical Self-Hosting**:
  - `snc_self.sn` + modular compiler crates (`snc_lexer`, `snc_pe_elf`, `snc_arm64`, `snc_macho`, `snc_ed25519`, `snc_ssa*`, `snc_regalloc`, `snc_autovec`, `snc_lsp`, `snc_dap`, `snc_vm`, ...) compile themselves to bit-identical fixed point (`SHA256(Stage2) == SHA256(Stage3)`) while passing `--strict --forbid-unsafe` (`smt=0`, `unsafe=0`).

---

## 🔄 3-Stage Self-Hosting Bootstrap

```powershell
.\bin\snc.exe build selfhost\snc_self.sn -o build\snc1.exe
.\build\snc1.exe build selfhost\snc_self.sn -o build\snc2.exe
.\build\snc2.exe build selfhost\snc_self.sn -o build\snc3.exe
# Verify bit-identical fixed point:
(Get-FileHash build\snc2.exe).Hash -eq (Get-FileHash build\snc3.exe).Hash
# Strict Micro-TCB self-audit:
.\build\snc3.exe verify selfhost\snc_self.sn --strict --forbid-unsafe
```
