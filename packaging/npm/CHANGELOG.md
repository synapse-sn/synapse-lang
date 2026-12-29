# Changelog

All notable changes to the `synapse-lang` npm distribution package are documented in this file.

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
