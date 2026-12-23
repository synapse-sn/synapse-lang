---
name: synapse-lang
description: Official AI agent guide for writing, verifying, optimizing, and deploying production Synapse Lang (.sn v4.0.0) programs using the 0-dep self-hosting compiler snc.
---

# Synapse Lang v4.0.0 Official AI Agent Skill

Use this skill whenever creating, editing, auditing, verifying, or building `.sn` (Synapse Lang) source files with `snc`.

## 1. Fast Development & Verification Loop

Always follow the 3-stage AI-native feedback loop:
1. **Instant VM test + leak audit** (`< 30ms`):
   ```bash
   snc test --vm --leak-fail path/to/file.sn
   ```
2. **Strict static & Micro-TCB verification** (zero cache trust + `verdict.assumptions.json`):
   ```bash
   snc verify path/to/file.sn --strict --forbid-unsafe --emit-verdict out/verdict.assumptions.json
   # Also supports --require-unsafe-blocks and while ... invariant { ... } inductive proofs
   ```
3. **Release (`--release`/`-O3`) / Cross-target build**:
   ```bash
   snc build path/to/file.sn --release --incremental -o out/app.exe
   # Targets: native | native-dll | elf64 | elf64-dyn | elf64-so | arm64-linux | arm64-macos | wasm | bytecode
   # Extra flags: --lto | --pgo-gen | --pgo-use <prof> | --emit-wit | --debug (emits .sncdbg.json + DWARF v5 .dwarf + Windows MSF 7.0 .pdb)
   # Package ops: snc pkg resolve <range> <ver> | keygen <pref> | sign-pk/verify-pk | sign/verify-sig
   # IDE/Debug servers: snc lsp (LSP 3.0) | snc dap (DAP debugger)
   ```

## 2. Language Contracts & Safety Rules (Must Follow)

- **Explicit Effects**: Every function defaults to `effects { pure }`. Declare exact required effects (`io`, `fs_read`, `fs_write`, `shell`, `ffi`, `mem`). Never over-grant effects.
- **Immutability by Default**: Use `let x = ...;` unless mutated (`let mut x = ...;`). Assigning to immutable locals or parameters fails with `E45`.
- **Ownership v2 & Zero Leaks**:
  - Prefer `let own buf = mem_alloc(n);` or `region r(cap) { let p = r.alloc(n); ... }` over manual `mem_free`.
  - Never use a variable after `move(x)` or `drop(x)`, and never escape a `region` pointer via `return`, struct fields, or `mem_set_i64`.
- **CaMeL Security Types**:
  - Keep untrusted inputs typed as `Tainted<T>`; sanitize via `sanitize_i32(...)` before passing to `io`/`fs_write`/`shell`/`ffi` sinks (`E81`).
  - Never print or log `Secret<T>` values (`E82`).
- **Contracts (`requires`/`ensures`) & Strict Division**:
  - Under `--strict`, prove divisors non-zero (via `if d == 0 { return ...; }` or `requires { d != 0 }`) to satisfy `V=71`.
  - Provide `requires`/`ensures` clauses on public domain functions so `snc verify --strict` proves them automatically (`V=72`/`V=73`).
- **Exhaustive `match`**: Every `enum` `match` must cover all variants or include `_ => ...` (`E83`).

## 3. Performance Best Practices (SSA `-O3` + AVX2 AutoVec + O(1) Slab)

- **Always build benchmarks & production binaries with `--release` (`-O3`)**: enables Flat-Array SSA IR, Non-Escaping Struct SROA (0 heap allocs), GVN/LICM/If-Conversion, RPO Loop-PHI Coalescing, Loop Rotation, VEX3 `f64`, 14-GPR/16-XMM Linear-Scan RegAlloc, Leaf Frameless/Shrink-Wrap, AVX2 256-bit Auto-Vectorization, and Whole-Program LTO/DFE.
- **High-Frequency Allocations**: Import `use std.alloc;` (`slab_new`, `slab_alloc`, `slab_free`, `slab_destroy`) for O(1) segregated slab allocation (~2.7× faster than Windows `HeapAlloc`/`Box::new`).
- **Rust-Parity Language Features**: Use `struct Pair<A, B>`, `fn f<T: Trait>`, `type Out;` associated types, `dyn_box::<Trait, Concrete>`, `?`, `if let`, `while let`, `&'a T`, `async fn`/`.await` (`use std.async_rt;`), `use std.sync;` (`Mutex`/`RwLock`/`Channel`), `macro_rules!`, `#[derive(Clone, PartialEq, Default)]`, and `unsafe { ... }` (audited in `verdict.assumptions.json`).

## 4. Incremental Opaque Cache & Self-Hosting Maintenance

- `snc check <file.sn> [--strict]` uses declaration-level Opaque dual-hash caching (`entry_body_sha256` + `deps_interface_sha256`). Pass `--no-cache` to force a cold check.
- When modifying compiler sources under `selfhost/`, ALWAYS verify the **3-stage self-hosting fixed point** (`snc1 -> snc2 -> snc3`, `SHA256(snc2) == SHA256(snc3)`) and run all test suites under `tests/` before promoting `bin/snc.exe`.

## 5. Common Pitfalls to Avoid

- Do NOT emit UTF-8 BOM (`\xEF\xBB\xBF`) at the start of `.sn` files.
- Do NOT `use std.net_posix;` / `std.thread_posix;` in Windows PE32+ builds (they bind `libc.so.6`; use `std.net` / `std.thread` on Windows and `*_posix` on `--target elf64-dyn`).
- For `snc test`, name test functions `pub fn test_<name>() -> i64` returning `0` on pass and non-zero error code on failure.
