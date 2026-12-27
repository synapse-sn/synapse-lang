# Changelog

All notable changes to the `synapse-lang` npm distribution package are documented in this file.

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
