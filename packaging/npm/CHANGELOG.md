# Changelog

All notable changes to the `synapse-lang` npm distribution package are documented in this file.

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
