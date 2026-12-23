---
name: synapse-lang
description: Official AI agent guide for writing, verifying, optimizing, and deploying production Synapse Lang (.sn v2.0.0) programs using the 0-dep self-hosting compiler snc.
---

# Synapse Lang v2.0.0 Official AI Agent Skill

Use this skill whenever creating, editing, auditing, verifying, or building `.sn` (Synapse Lang) source files with `snc`.

## 1. Fast Development & Verification Loop

Always follow the 3-stage AI-native feedback loop:
1. **Instant VM test + leak audit** (`< 30ms`):
   ```bash
   snc test --vm --leak-fail path/to/file.sn
   ```
2. **Strict static & Micro-TCB verification** (zero cache trust + `verdict.assumptions.json`):
   ```bash
   snc verify path/to/file.sn --strict --emit-verdict out/verdict.assumptions.json
   ```
3. **Native / Cross-target build**:
   ```bash
   snc build path/to/file.sn -o out/app.exe
   # Other targets: native-dll | elf64 | elf64-dyn | elf64-so | wasm | bytecode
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

## 3. Performance Best Practices (Optimizer v2)

- **Pure Leaf Numeric / DSP Kernels**: Keep inner-loop functions free of user/runtime calls so `snc_opt` promotes up to **6 hot `f64` locals into `xmm6..xmm11`** and **7 hot `i64` locals into callee-saved GPRs**.
- **Direct `f64` Expressions**: Use typed `f64` locals (`let x: f64 = ...;`) and infix `+`, `-`, `*`, `/` or `f64_fma(a, b, c)` for zero-GPR-crossing SSE2/FMA3 codegen.
- **Small Hot Helpers**: Functions with `<= 44` tokens and `<= 4` parameters are automatically inlined inside loops with zero-copy GPR aliasing.
- **0-Dep Cross-Platform Math**: Import `use std.math;` for bit-identical `f64_sin`, `f64_cos`, `f64_tan`, `f64_exp`, `f64_log`, `f64_pow`, `f64_atan`, `f64_atan2` across Windows, Linux, VM, and WASM.

## 4. Incremental Opaque Cache & Self-Hosting Maintenance

- `snc check <file.sn> [--strict]` uses declaration-level Opaque dual-hash caching (`entry_body_sha256` + `deps_interface_sha256`). Pass `--no-cache` to force a cold check.
- When modifying compiler sources under `selfhost/`, ALWAYS verify the **3-stage self-hosting fixed point** (`snc1 -> snc2 -> snc3`, `SHA256(snc2) == SHA256(snc3)`) and run all test suites under `tests/` before promoting `bin/snc.exe`.

## 5. Common Pitfalls to Avoid

- Do NOT emit UTF-8 BOM (`\xEF\xBB\xBF`) at the start of `.sn` files.
- Do NOT `use std.net_posix;` / `std.thread_posix;` in Windows PE32+ builds (they bind `libc.so.6`; use `std.net` / `std.thread` on Windows and `*_posix` on `--target elf64-dyn`).
- For `snc test`, name test functions `pub fn test_<name>() -> i64` returning `0` on pass and non-zero error code on failure.
