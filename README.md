# ⚡ Synapse Lang (`snc`) v1.5.0

> **100% Pure `.sn` Self-Hosting Optimizing Compiler (`snc_opt`) & AI · SNN · AVX2/128-bit FMA3 (Auto SSE2 Fallback) Self-Evolving Runtime (0% Cargo / Rust / LLVM / MSVC Dependency)**  
> 🌐 **Language / 언어**: **English (Global)** | [한국어 (Korean)](./README.ko.md)  
> **Latest Release**: [v1.5.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v1.5.0) | **Language Spec**: [SPEC.md](./SPEC.md)

`Synapse Lang` pairs **Zero-Lifetime Ownership v2 (Field Split-Borrow, O(1) `region` Bump Arena, RAII Auto-Drop)** with first-class **Effects & Contracts**. During development and AI agent loops, it runs instantaneously in a **Generational Memory-Guarded Bytecode VM (`--vm`)** powered by **Time-Series Self-Evolution (`evolve`)** and a **Deterministic Q16.16 SNN (`snn`)**; for release, a single `snc.exe` binary compiles directly to **Windows PE32+ (`.exe`/`.dll`), Linux ELF64 (static PIE & dynamic `.so`), WebAssembly 1.0 (`.wasm`), and `.snb` bytecode** with zero external toolchain dependencies.

---

## 📌 Table of Contents
1. [Installation & Quick Start](#-installation--quick-start)
2. [CLI Reference (16 Subcommands)](#-cli-reference)
3. [Build Targets](#-build-targets)
4. [Language Overview](#-language-overview)
5. [C · C++ · Rust · Linux `.so` Interop](#-c--c--rust--linux-so-interop)
6. [Standard Library (`std/`)](#-standard-library-std)
7. [Debugging · Verification · Package Lockfile](#-debugging--verification--package-lockfile)
8. [3-Stage Self-Hosting Bootstrap](#-3-stage-self-hosting-bootstrap)

---

## 🚀 Installation & Quick Start

### 1. Download Single Binary (Recommended)
Download `snc.exe` (`2,544,640 B`) from [v1.5.0](https://github.com/synapse-sn/synapse-lang/releases/tag/v1.5.0) and place it in `bin/snc.exe` (or on your `PATH`). No Cargo, Rust, LLVM, or MSVC installation is required.

```powershell
# Verify SHA-256 checksum (v1.5.0)
Get-FileHash .\snc.exe -Algorithm SHA256
# Expected: 17D3350212E6CB2CA71EB2D8358F93BB210BF6C78C03EA81F71484E4652307F7
```

### 2. Initialize & Run Your First Project
```powershell
# Create a project (synapse.toml + src/main.sn)
.\bin\snc.exe init my_app
cd my_app

# Static effect & contract verification + immediate run
..\bin\snc.exe verify src\main.sn --strict
..\bin\snc.exe run src\main.sn

# Build native PE32+ executable (+ debug symbol file .sndbg.json)
..\bin\snc.exe build src\main.sn --debug -o out\my_app.exe
```

From the monorepo root (`synapse-kit/`), you can also use the Cargo-free Bun scripts:
```powershell
bun run lang:verify      # Strict verification of selfhost/snc_self.sn
bun run lang:check       # Incremental check
bun run lang:test        # Run stdlib unit tests
bun run lang:bootstrap   # 3-stage fixed-point self-hosting bootstrap
bun run lang:lsp         # Launch 0-Dep pure .sn LSP server (stdio JSON-RPC 2.0)
```

---

## 💻 CLI Reference

| Command | Description |
| :--- | :--- |
| `snc init [dir]` | Scaffold `synapse.toml` and starter `src/main.sn` |
| `snc build <in.sn> [--target <t>] [--debug] [--emit-map <m.json>] [-o <out>]` | Build native `.exe`/`.dll`, Linux ELF64, `.wasm`, or `.snb` bytecode |
| `snc run <in.sn> [--vm] [--sandbox] [--allow-effects=...] [--max-steps=N] [--leak-fail] [--json]` | Run natively or immediately inside the generational-guarded bytecode VM |
| `snc check <in.sn> [--strict\|--own-strict] [--json] [--no-cache]` | Fast incremental syntax, type, effect & Ownership v2 (8 static checks + AI Fix-It JSON) |
| `snc verify <in.sn> [--strict]` | Security checks (div-by-zero, effect isolation) + relational SMT contract verification |
| `snc test <test.sn> [--vm] [--sandbox] [--leak-fail] [--json]` | Auto-discover and run `fn test_*()` (VM mode: SNN test ordering + leak audit + time-series) |
| `snc eval "<expr>" [--json] [--sandbox]` | Immediately evaluate an inline expression in the bytecode VM |
| `snc repl` | Interactive Python-style REPL (`let`/`fn` persistence, `:reset`, `:quit`) |
| `snc vm-rpc` | Persistent NDJSON JSON-RPC worker for AI agents & MCP (`eval`/`run`/`test`/`check`/`shutdown`) |
| `snc evolve <status\|report\|seeds\|rollback\|reset>` | Time-series ledger, integer EMA regression alerts, counterexample immunity & TS-PGO hotspots |
| `snc snn <status\|predict <f>\|train\|reset>` | Deterministic Q16.16 LIF+STDP SNN test-failure prediction, tiering & offline training |
| `snc cimport <hdr.h> --dll <lib.dll> [-o <out.sn>]` | Generate `extern "C"` `.sn` bindings from a C header (including `...` varargs) |
| `snc rsimport <lib.rs> --dll <crate.dll> [-o <out.sn>] [--shim <bridge.rs>]` | Generate `extern "Rust"` bindings + `catch_unwind` panic-safe `cdylib` shim |
| `snc cppimport <hdr.hpp> --dll <lib.dll> [-o <out.sn>] [--shim <bridge.cpp>]` | Generate `extern "C++"` class/namespace bindings + `try/catch` exception-safe shim |
| `snc bindgen <in.sn> --tauri --dll <name.dll> [-o <dir>]` | Generate Tauri v2 PE32+ DLL + SHA-256 verification + `sn_ipc.ts` + `sn-capabilities.json` |
| `snc pkg <list\|add\|sync\|lock\|verify>` | Manage local & `https://` Git deps + deterministic SHA-256 `synapse.lock` verification |
| `snc hash <file>` | 0-Dep FIPS 180-4 SHA-256 hash and byte length |
| `snc trace <bin.sndbg.json> <rva>` | Symbolize crash RVA/offset back to `fn=<name> \| line=<L> \| off=+<N>` |
| `snc lsp` | 0-Dep stdio JSON-RPC 2.0 LSP server (diagnostics, hover, definition, completion, `16 MiB` DoS cap) |
| `snc bootstrap` | 3-stage self-hosting compilation & bit-identical `Stage2 == Stage3` verification |
| `snc clean` | Remove build caches and temporary artifacts |

---

## 🎯 Build Targets

```powershell
# 1. Windows x86-64 executable (PE32+, ASLR/DEP/HighEntropyVA, default)
snc build examples\v1_showcase.sn -o app.exe

# 2. Windows x86-64 shared library (PE32+ DLL with .edata exports + static multi-DLL .idata imports)
snc build examples\tauri_core_demo.sn --target native-dll -o core.dll

# 3. Linux x86-64 static PIE executable (0% dynamic loader, direct kernel syscalls)
snc build examples\bench_vs_rust.sn --target elf64 -o bench_linux

# 4. Linux x86-64 dynamic PIE executable (links libc.so.6 / libm.so.6 / custom .so via System V AMD64 ABI)
snc build linux_app.sn --target elf64-dyn -o linux_app

# 5. WebAssembly 1.0 MVP module (.wasm, directly runnable in Bun / browsers / Wasmtime)
snc build math_mod.sn --target wasm -o math_mod.wasm

# 6. Portable bytecode module (.snb, for instant VM execution)
snc build app.sn --target bytecode -o app.snb
```

---

## 🧠 v1.1.0 Highlights: Better-Than-Rust Ownership · VM · Time-Series · SNN

### 1. Zero-Lifetime (`'a`-Free) Ownership v2
- **`let own` + RAII Auto-Drop / `move` / `drop`**: Deterministic scope/early-return deallocation with all 8 static ownership checks (`E_OWN_USE_AFTER_MOVE`, `E_OWN_USE_AFTER_DROP`, `E_OWN_DOUBLE_FREE`, `E_OWN_BORROW_MUT_CONFLICT`, `E_OWN_BORROW_ALIAS_CONFLICT`, `E_OWN_MUTATE_WHILE_BORROWED`, `E_OWN_REGION_ESCAPE`, `E_OWN_MAYBE_MOVED`) emitting machine-readable AI Fix-It JSON (`--json`).
- **Field-Level Split Borrow + NLL-Lite**: Concurrent `&mut p.a` and `&mut p.b` allowed with automatic borrow release after last use.
- **Nested `region r(cap) { ... }`**: 10-instruction inline x86-64 O(1) bump allocator + static escape prevention + O(1) bulk free on scope exit.

### 2. Generational Memory-Guarded VM + AI Sandbox + Time-Series + Q16.16 SNN
```powershell
# Miri-grade generational heap guard (UAF / Double-Free / OOB / 0-leak) + SNN predictive test ordering
snc test --vm --sandbox --leak-fail --json tests\ownership_v2_test.sn

# Inline eval / Interactive REPL / Persistent AI JSON-RPC worker
snc eval "100 / 4 + 17" --json
snc repl
snc vm-rpc

# Time-series EMA regression telemetry & Q16.16 SNN risk prediction
snc evolve status
snc evolve report
snc snn predict tests\ownership_v2_test.sn
```

### 3. Real Benchmarks vs Rust `-O3` (Windows x86-64, Same Machine Median)

| Benchmark | Synapse v1.4.0 | **Synapse v1.5.0 (`snc_opt`)** | Rust (`rustc -O3 target-cpu=native`) | Result |
| :--- | :---: | :---: | :---: | :---: |
| **Single-File Compile Time** | 34 ms | **24 ms** | 1,049 ms | **43.7× faster** |
| **Self-Compilation (`snc_self`, 19 modules)** | 16,812 ms | **5,531 ms** | — | **3.04× self-speedup** |
| **7-GPR Tight Loop (100M iters, checksum `663136429`)** | 156 ms | **16 ms** | 16 ms | **9.75× over v1.4.0 · Ties Rust `-O3`** |
| **Small Leaf Function Calls (50M iters)** | 375 ms | **109 ms** | 46 ms | **3.44× over v1.4.0** |
| **Pure Scalar `f64` Biquad+Clipper (10M samples)** | 360 ms | **94 ms** | 34 ms | **3.83× over v1.4.0** |
| **Total (3-Workload Sum)** | 891 ms | **219 ms** | 96 ms | **4.07× over v1.4.0** |
| **1,000,000 Struct Alloc + Sum + Free** | `region` 0 ms | **`region` 0 ms** (5 KB) | `Box::new` 31 ms | **30×+ faster**, 0 `'a` annotations |
| **204.8M MAC DSP FIR (4096-tap × 50k)** | AVX2+FMA3 16 ms | **AVX2+FMA3 16 ms** (12.8 GMAC/s) | 78 ms | **4.88× faster** |
| **10-Band Stereo EQ (64s × 200k)** | 0.86 µs / 5.23 µs | **64-bit 0.86 µs/blk · 128-bit `dd128` 5.23 µs/blk** | 2.14 µs/blk (64-bit) | **64-bit 2.49× faster · 128-bit `-638 dB`** |
| **Built-in Q16.16 SNN Inference (16→16→4, T=8)** | 16 µs / call | **16 µs / call** | — | 0% external ML deps |

### 4. v1.2.2 Production Hardening · Lock-Free Atomics · AVX2/128-bit FMA3 SIMD · Auto SSE2 Fallback
- **CPUID Runtime Detection + Pure SSE2 Fallback**: Built-in `cpu_features()` (one-time CPUID+XGETBV probe cached in `.idata` for ~1 ns dispatch) and `cpu_set_features(mask)`. All 9 AVX2/FMA3/128-bit kernels transparently fall back to pure baseline SSE2 (including exact Dekker/Veltkamp `TwoProd` + Knuth `TwoSum`) on older x86-64 CPUs with zero `SIGILL` crashes.
- **Guaranteed PE32+ DLL Runtime**: `--target native-dll` always emits a 4-section PE32+ DLL with all 19 `KERNEL32.dll` runtime imports (`HeapAlloc`, `HeapFree`, `region`, `str_cat`, CPUID cache) even without `extern "C"` declarations.
- **Lock-Free Atomics**: `atomic_load`, `atomic_store` (`xchg`), `atomic_add` (`lock xadd`), `atomic_cas` (`lock cmpxchg`), `atomic_fence` (`mfence`) + 64B cache-line-isolated lock-free SPSC ring buffer ([std/atomic.sn](./std/atomic.sn)).
- **SSE2 / AVX2 / 128-bit FMA3 SIMD**: `f64_fma`, `simd_f32x4_add|mul`, `simd_f32x8_add|mul|fma`, `simd_f32_dot`, `simd_f32_gain`, `simd_f32_mac_buf`, `simd_biquad_stereo_f32` (`f64x2`), **`simd_biquad_stereo_dd128` (128-bit Double-Double, 106-bit significand, `-638 dB` floor)** + [std/f128.sn](./std/f128.sn).
- **Real-Time Audio DSP ([std/audio.sn](./std/audio.sn))**: Win32 `VirtualLock` RAM pinning + Windows MMCSS `Pro Audio` thread scheduling + Biquad IIR filter.
- **7-Suite Hardening & Fuzzing Verification**: Verified across VM + Native + Pure DLL + Linux ELF64 including [tests/hardening_suite_test.sn](./tests/hardening_suite_test.sn) and [tests/dll_runtime_host_test.sn](./tests/dll_runtime_host_test.sn).

### 5. v1.5.0 Optimizing Compiler Pass (`selfhost/snc_opt.sn`)
- **Loop-Weighted 7-GPR Linear Register Allocator**: Scores locals by loop nesting depth (`1 / 16 / 256 / 1024`) to promote the top 6–7 hot integer/pointer locals into callee-saved GPRs (`rbx, r12..r15, rsi, rdi`), while keeping `f64` locals in L1 `[rbp+disp]` for fused SSE2 memory operands without GPR↔XMM crossing penalties. Automatically preserves `rdi` on `elf64-dyn`/`elf64-so` targets and loops containing division or external FFI calls.
- **Automatic Small Non-Recursive Function Inlining (with v1.4.0 Safety Guards)**: Inlines small functions (`arity <= 4`, `3 <= blen <= 40`, depth `< 2`) directly into the caller scope with zero stack frames and zero-label expansion for single-expression `{ return <expr>; }`, while excluding generic, security-typed (`Tainted`/`Secret`/`Trusted`), contracted (`requires`/`ensures`), `match`, `trait`, and `impl` functions.
- **Pure-XMM `f64` Expression Tree Evaluator & `i64` Fast Paths**: Evaluates nested `f64_add/sub/mul/div/lt/eq/from_i64` trees inside `xmm0..xmm5` with zero stack spills, alongside 1-cycle `lea` for `* 3/5/9`, 64-bit immediate/register `imul`, and spill-free bitwise/comparison fast paths.

---

## ✍️ Language Overview

Run the complete runnable showcase via `snc run examples\v1_showcase.sn` ([examples/v1_showcase.sn](./examples/v1_showcase.sn)):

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

// Relational postcondition verified statically by `snc verify --strict`
pub fn safe_limit(x: i64, limit: i64) -> i64
  ensures { result <= limit }
  effects { pure }
{
  return clamp(x, 0, limit);
}

pub fn main() -> i32 effects { io, ffi, mem } {
  // owned RAII (auto-calls Vec2::drop on scope exit) + LIFO defer
  owned let v = Vec2::new(3.0, 4.0);
  defer { print_i64(999); }
  print_i64(f64_to_i64(v.norm_sq())); // 25

  // Enum pattern matching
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

  // Array literal + inline lambda passed directly to C qsort
  let arr = [30, 10, 20];
  qsort(arr, 3, 8, |pa, pb| mem_get_i64(pa, 0) - mem_get_i64(pb, 0));
  print_i64(arr[0] * 100 + arr[1] * 10 + arr[2]); // 1230

  // String concatenation + str_from_i64
  print_i64(strlen("Synapse-v1.0:" + str_from_i64(safe_limit(99, 50)))); // 15
  return 0;
}
```

### Effects & Ownership
- **`effects { ... }`**: Functions must explicitly declare any capabilities they use (`pure`, `io`, `fs_read`, `fs_write`, `shell`, `ffi`, `mem`). Calling `extern "C"`, file I/O, or raw memory builtins from a `pure` function is rejected at compile time.
- **`owned let` + `move(x)`**: `owned let` bindings automatically invoke `drop` or `mem_free` on every scope exit. Reading a binding after `move(x)` fails at compile time (`ERR 48`), preventing use-after-move and double-free bugs.

---

## 🔗 C · C++ · Rust · Linux `.so` Interop

### 1. C Libraries (`.h` Auto-Import · Varargs · By-Value Structs)
```powershell
snc cimport api.h --dll mylib.dll -o mylib_bind.sn
```
- Supports up to **12 arguments**, `i32`/`i64`/`f64`/`f32`(XMM) ABI, C varargs (`...` such as `sprintf`/`printf`), callbacks (`fn_addr(cb)` or inline `|a, b| ...`), and 4B/8B by-value C struct packing (`pack_u8_4`, `pack_u32_2`, `unpack_lo32`, `unpack_hi32`).
- Runnable example: [examples/c_interop_demo.sn](./examples/c_interop_demo.sn)

### 2. Rust Crates (`snc rsimport`)
```powershell
# Auto-bridge pub fn + &str / String / Option<i64> / Result<i64, _>
snc rsimport src\lib.rs --dll my_crate.dll -o rs_bind.sn --shim src\sn_shim.rs
rustc --crate-type=cdylib -O src\lib.rs -o my_crate.dll
```
- Every generated shim wraps calls in `std::panic::catch_unwind`, preventing Rust panics from unwinding across the FFI boundary.

### 3. C++ Classes, Namespaces & Mangled Symbols (`snc cppimport`)
```powershell
# Auto-bridge constructors (<Cls>_new), destructors (<Cls>_delete), public methods & std::string
snc cppimport geom.hpp --dll geom.dll -o geom_bind.sn --shim geom_shim.cpp
g++ -shared -O2 geom_shim.cpp -o geom.dll -static-libgcc -static-libstdc++
```
- Every generated C++ shim wraps calls in `try { ... } catch (...)` for exception safety.
- Direct shim-free C++ mangled symbol imports are also supported:
  ```synapse
  extern "C++" from "my_cpp.dll" {
    fn add_mangled(a: i32, b: i32) -> i32 as "_ZN10direct_cpp11add_mangledEii";
  }
  ```

### 4. Linux `.so` Dynamic Linking (`--target elf64-dyn`)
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

## 📚 Standard Library (`std/`)

| Module | Purpose |
| :--- | :--- |
| [std/vec.sn](./std/vec.sn), [std/map.sn](./std/map.sn), [std/str.sn](./std/str.sn), [std/collections.sn](./std/collections.sn) | Dynamic vector, integer/string hash maps (`StrMap`), string utilities, in-place quicksort & binary search |
| [std/path.sn](./std/path.sn), [std/utf8.sn](./std/utf8.sn), [std/env.sn](./std/env.sn), [std/json.sn](./std/json.sn), [std/rand.sn](./std/rand.sn) | Path utilities with traversal guard, strict RFC 3629 UTF-8, CLI/env vars, JSON parser, XorShift64* PRNG |
| [std/arena.sn](./std/arena.sn), [std/own.sn](./std/own.sn), [std/result.sn](./std/result.sn) | Linear arena, first-class ownership (`OwnBox`, `Rc`, `Arc`, `Region`), result helpers |
| [std/snn.sn](./std/snn.sn) | First-class deterministic Q16.16 SNN (`snn_new`, `snn_step`, `snn_reward_stdp`) |
| [std/atomic.sn](./std/atomic.sn), [std/simd.sn](./std/simd.sn), [std/audio.sn](./std/audio.sn), [std/f128.sn](./std/f128.sn) | Lock-free Atomics & SPSC, AVX2/128-bit FMA3 SIMD, `VirtualLock`+MMCSS Audio, 128-bit Double-Double (`-638 dB`) |
| [std/math.sn](./std/math.sn), [std/float.sn](./std/float.sn) | Integer & floating-point math |
| [std/sanitize.sn](./std/sanitize.sn), [std/policy.sn](./std/policy.sn) | Taint sanitization & security policy helpers |
| [std/ffi.sn](./std/ffi.sn) | Safe dynamic DLL invocation (`dll_call0`~`8`, `dll_call_f64_1`~`4`) |
| [std/thread.sn](./std/thread.sn), [std/sync.sn](./std/sync.sn) | Native Win32 OS threads (`CreateThread`), `CriticalSection` mutex, sleep |
| [std/net.sn](./std/net.sn), [std/net_posix.sn](./std/net_posix.sn), [std/https.sn](./std/https.sn) | Win32 TCP client/server/DNS (`getaddrinfo`), Linux POSIX sockets, `winhttp.dll` native TLS 1.2/1.3 HTTPS |

> 💡 **VS Code Extension**: Zero-dependency `.sn` TextMate syntax + `snc lsp` extension is included under [editors/vscode/](./editors/vscode).

---

## 🔍 Debugging · Verification · Package Lockfile

```powershell
# 1. Emit debug symbols & symbolize crash RVA
snc build app.sn --debug -o app.exe
snc trace app.exe.sndbg.json 0x1D4F
# Output: [snc trace] fn=main | line=43 | off=+16

# 2. Relational contract & security verification
snc verify app.sn --strict
# Blocks violated postconditions (e.g. `ensures { result <= limit }`) with ERR V=72

# 3. Dependencies, remote Git sync & SHA-256 lockfile verification
snc pkg add mylib ./libs/mylib
snc pkg add remote_dep https://github.com/org/repo.git
snc pkg sync       # Safe shallow clone into .synapse_deps/<name>
snc pkg lock       # Write deterministic SHA-256 hashes into synapse.lock
snc pkg verify     # Fails with ERR L=7 on any 1-byte tampering
```

---

## 🔁 3-Stage Self-Hosting Bootstrap

The entire compiler lives in 19 pure `.sn` modules (including `snc_opt.sn`) under [selfhost/](./selfhost). After modifying the compiler, verify the 3-stage bit-identical fixed point (`Stage2 == Stage3`) with one command:

```powershell
.\bin\snc.exe bootstrap
# [bootstrap] FIXED-POINT OK 2544640B (SHA256: 17D33502...52307F7)
```
