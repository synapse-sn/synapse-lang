# ⚡ Synapse Lang (`snc`) v1.0.0

> **100% Pure `.sn` Self-Hosting Native Compiler (0% Cargo / Rust / LLVM / MSVC Dependency)**  
> 🌐 **Language / 언어**: **English (Global)** | [한국어 (Korean)](./README.ko.md)  
> **Latest Release**: [synapse-lang-v1.0.0](https://github.com/synapse-sn/synapse-kit/releases/tag/synapse-lang-v1.0.0) | **Language Spec**: [SPEC.md](./SPEC.md)

`Synapse Lang` is a systems programming language with first-class **Effects, Contracts, and Ownership** that compiles directly from a single self-hosted binary (`snc.exe`) to **Windows PE32+ (`.exe`/`.dll`), Linux ELF64 (static PIE & dynamic `.so`), and WebAssembly 1.0 (`.wasm`)** in milliseconds — with zero external linker or LLVM dependency.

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
Download `snc.exe` (`952,832 B`) from [synapse-lang-v1.0.0](https://github.com/synapse-sn/synapse-kit/releases/tag/synapse-lang-v1.0.0) and place it in `lang/bin/snc.exe` (or on your `PATH`). No Cargo, Rust, LLVM, or MSVC installation is required.

```powershell
# Verify SHA-256 checksum (v1.0.0)
Get-FileHash .\snc.exe -Algorithm SHA256
# Expected: 0E16BA232DE7EF1B9C2738C947F1336A1FABEC5172C87A620F86DEC2E31033B3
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
| `snc build <in.sn> [--target <t>] [--debug] [--emit-map <m.json>] [-o <out>]` | Build native `.exe`/`.dll`, Linux ELF64, or `.wasm` |
| `snc run <in.sn>` | Compile to a temporary binary, execute, and clean up |
| `snc check <in.sn> [--strict] [--no-cache]` | Fast incremental syntax, type, and effect check |
| `snc verify <in.sn> [--strict]` | Security checks (div-by-zero, effect isolation) + relational SMT contract verification |
| `snc test <test.sn>` | Auto-discover and run all `fn test_*()` functions |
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
```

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
| [std/vec.sn](./std/vec.sn), [std/map.sn](./std/map.sn), [std/str.sn](./std/str.sn) | Dynamic vector, hash map, string utilities |
| [std/arena.sn](./std/arena.sn), [std/result.sn](./std/result.sn) | Arena allocator, result helpers |
| [std/math.sn](./std/math.sn), [std/float.sn](./std/float.sn) | Integer & floating-point math |
| [std/sanitize.sn](./std/sanitize.sn), [std/policy.sn](./std/policy.sn) | Taint sanitization & security policy helpers |
| [std/ffi.sn](./std/ffi.sn) | Safe dynamic DLL invocation (`dll_call0`~`8`, `dll_call_f64_1`~`4`) |
| [std/thread.sn](./std/thread.sn), [std/sync.sn](./std/sync.sn) | Native Win32 OS threads (`CreateThread`), `CriticalSection` mutex, sleep |
| [std/net.sn](./std/net.sn), [std/https.sn](./std/https.sn) | Win32 `ws2_32.dll` TCP sockets & `winhttp.dll` native TLS 1.2/1.3 HTTPS |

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

The entire compiler lives in 13 pure `.sn` modules under [selfhost/](./selfhost). After modifying the compiler, verify the 3-stage bit-identical fixed point (`Stage2 == Stage3`) with one command:

```powershell
cd lang
.\bin\snc.exe bootstrap
# [bootstrap] FIXED-POINT OK 952832B | 547ms
```
