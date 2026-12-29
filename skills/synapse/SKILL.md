---
name: synapse
description: Build, verify, test, and debug Synapse Lang (.sn) programs using the zero-dependency native snc compiler, static SMT verifier, bytecode sandbox VM, and stdlib modules. Use whenever editing .sn source files, resolving snc E45-E96 diagnostics, writing formal contracts (requires/ensures/prove/#[never_panics]/#[total]), or running deterministic sandbox/property/model-checking tests.
---

# Synapse Lang (`snc`) Official Agent Skill

Synapse Lang is a self-hosted, zero-dependency, native-compiling systems language (`bin/snc` / `bin/snc.exe`) featuring OWN-ISLAND memory safety, static effect checking, built-in interval/difference-graph SMT proofs, and a generational-heap bytecode VM.

## Core CLI Commands

| Command | Purpose |
| :--- | :--- |
| `snc build <file.sn> --release [--notes] [-o out.exe]` | Native AOT build (`--release` enables SSA O3 + Translation Validation + AVX2 autovec; `--cpu sse2` emits 0-VEX baseline; `--notes` prints optimization/fallback diagnostics) |
| `snc check <file.sn> [--strict] [--json]` | Fast syntax + OWN-ISLAND + effect + SMT check with `b6:` length-framed opaque-interface early-cutoff cache |
| `snc verify <file.sn> [--strict] [--json] [--emit-verdict out.json]` | Full Micro-TCB formal verification emitting FIPS SHA-256 verdict with `smtWitness`, `knownFacts`, and `suggestedContract` |
| `snc run <file.sn> --vm [--sandbox] [--seed N] [--trace-tail] [--leak-fail] [--check-ct] [--json]` | Instant bytecode VM execution with Miri-style seeded allocation randomization, 256-event crash ring buffer, leak audit, and constant-time `Secret<T>` audit |
| `snc test <file.sn> [--vm] [--incremental] [--seed N] [--cases N]` | Run `fn test_*()` and `fn prop_*(tape: i64)` tests (`--incremental` uses `b6:` cache) |
| `snc inspect --expanded [--with-uses] <file.sn>` | Print source after `#[cfg]`, `macro_rules!`, `#[derive(...)]`, `island`, `async`, and `gen` expansion |
| `snc cache prune [--dry-run]` | Safely prune `.snc_cache/` and `.synapse/cache/` entries tracked in `.snc_cache/manifest.txt` |

## Safety, Contracts, and Verification

### 1. Effects & OWN-ISLAND
Every function declares its effects: `pure`, `io`, `mem`, `fs_read`, `fs_write`, `net`, `shell`, `ffi`, `gc`.
- Use `mem_alloc` / `mem_free` symmetrically, or `defer { mem_free(p); }`, or `island` arenas (`use std.island;`).
- Verify zero leaks with `snc run <file.sn> --vm --sandbox --leak-fail`.

### 2. Static Proofs & Proof-Driven Optimization
```synapse
#[never_panics]
pub fn safe_div(x: i64, d: i64) -> i64
  requires { d > 0 }
  ensures { result >= 0 }
  effects { pure }
{
  let mut a = x;
  if a < 0 { a = 0 - a; }
  prove { a >= 0 && d > 0 };
  return a / d; // SMT proves d > 0 -> compiler strips runtime div0/-1 guard branch!
}

#[total]
pub fn countdown(n: i64) -> i64
  requires { n >= 0 }
  effects { pure }
{
  let mut i = n;
  let mut acc = 0;
  while i > 0 decreases { i } {
    acc = acc + i;
    i = i - 1;
  }
  return acc;
}
```

### 3. Constant-Time `Secret<T>` & Leveled Locks
- **`Secret<T>` (`E88` / VM `E_VM_CT_VIOLATION` exit `114`)**: Never branch (`if`/`while`/`match`), index arrays/memory, or divide/modulo (`/`, `%`) on a `Secret<T>` value. Use branchless bitwise masks (`ct_select`) instead.
- **Leveled Locks (`E89`)**: Use `lock_acquire_level(l, LEVEL)` / `lock_release_level(l, LEVEL)` from `std.verify` in strictly decreasing level order (`new_level < held_top_level`) to guarantee static deadlock freedom.

### 4. Declarative Macros & Zero-Socket Testing
- `#[derive(Clone, PartialEq, Default, Copy, Hash, Debug, Json, Cli, SqlRow, HttpApi)]`
- `#[derive(HttpApi)] struct S { route1: i64, route2: str }` generates:
  - `S_http_register(lb)` (registers `/S/<field>` to `S_handle_<field>` on `std.provide` `HttpLoopback`)
  - `S_http_dispatch(path, out_buf, cap)` (direct zero-socket dispatch)
  - `S_client_<field>(prov, out_buf, cap)` (typed client wrapper calling `svc_http_get`)
- `use std.verify;` provides `mc_explore` (explicit-state BFS model checker), `mc_liveness` (Buchi Tarjan SCC lasso detector), `mc_linearizable` (Wing-Gong DP concurrent history checker), `ReachTracker`, `verify_breaks`, and `bt1_encode`/`bt1_decode` replay tokens.

## Error Code Quick-Fix Table

| Code | Meaning | Standard Fix |
| :--- | :--- | :--- |
| `E45` | Immutable variable reassignment (`SN-MUT-001`) | Declare binding as `let mut x = ...;` before reassigning |
| `E46` | Compile-time division/modulo by constant zero (`SN-DIV0-001`) | Guard or remove constant `0` divisor |
| `E47` | Undeclared capability effect (`SN-EFF-001`) | Add missing effect (`mem`, `io`, `fs_read`, `net`, `ffi`, etc.) to `effects { ... }` |
| `E48` | Use-after-move (`SN-OWN-001`) | Avoid reading an `owned` binding after `move` or pass by borrow |
| `E71` | Potential division by zero (SMT) | Add `requires { d != 0 }` or guard `if d != 0 { ... }` |
| `E72`/`E73` | `ensures` / `requires` contract violation | Strengthen preconditions or branch guards; inspect `snc verify --json` `knownFacts` & `suggestedContract` |
| `E75` | `#[never_panics]` violation | Remove `panic`/`assert`, prove divisors non-zero, call only `#[never_panics]` callees |
| `E76` | `#[total]` violation | Remove IO/FS/Shell/FFI effects, replace `loop` with bounded `while ... decreases { ... }`, decrease self-recursion argument |
| `E77` | `prove { ... }` lemma unproved | Check `snc verify --json` `knownFacts` and add missing branch guard or `requires` |
| `E81` | Unsanitized `Tainted<T>` sink flow (`SN-TAINT-001`) | Sanitize with `sanitize_i32(val, min, max)` into `Trusted<T>` before passing to sink |
| `E82` | `Secret<T>` output/log leak (`SN-SECRET-001`) | Never pass `Secret<T>` to `print_*` / `sys_write_buf` |
| `E83` | Non-exhaustive `enum match` (`SN-MATCH-001`) | Handle all enum variants or add a `_ => { ... }` wildcard arm |
| `E86` | `unsafe` block forbidden (`--forbid-unsafe`) | Remove `unsafe { ... }` or use safe OWN-ISLAND / stdlib APIs |
| `E88` / `114` | Constant-time `Secret<T>` timing leak (`SN-CT-001`) | Replace secret-dependent branch, array/pointer index, or `/` `%` with bitwise mask operations |
| `E89` | Leveled lock order inversion (deadlock risk) | Acquire locks in strictly decreasing constant level order (`lvl_next < lvl_held`) |
| `E90`/`E91` | OWN-ISLAND escape / mutation after `freeze()` | Keep arena allocations inside island lifetime; finish writes before `freeze(isl)` |
| `E92` | Missing `gc` effect for Tier 3 `cslab_*` API | Add `gc` to `effects { ..., gc }` |
| `E96` | Parameter arity limit exceeded (`> 16`) | Group parameters into a `struct` |
| `102`/`103`/`104`/`106` | VM Div0 / Contract / Max-Steps / Effect-Denied | Check divisor/contract/loop bound or sandbox `--allow=...` flags |
| `107`/`108`/`109`/`110`/`111`/`112` | VM UAF / Double-Free / OOB / OOM / Leak / Frozen-Write | Re-run with `--vm --sandbox --seed 42 --trace-tail --json` to inspect `locals` and `trace_tail` |
