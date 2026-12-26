# Synapse Lang (`snc`)

Zero-dependency, self-hosting systems programming language uniting a native **Pure-VEX/FMA3/SSE2 AOT Compiler** and a **Production Bytecode VM Interpreter (`--vm` / `--sandbox`)** inside a single binary.

> **Disambiguation**: This package distributes **Synapse Lang** (`synapse-sn/synapse-lang`, `.sn` source files, `.snb` bytecode, compiler `snc`). It is **not affiliated with** Microsoft Azure Synapse Analytics or unrelated projects.

## Installation

```bash
# Global install with Bun (zero install scripts, instant offline binary resolution)
bun add -g synapse-lang

# Or add to a project for programmatic usage
bun add synapse-lang

# Or invoke directly without global install
bunx synapse-lang --version
```

## CLI Quick Start

```bash
# Check compiler & engine capabilities
snc --version

# Initialize a new project
snc init my_app
cd my_app

# Run strict Micro-TCB verification (zero unsafe, 3-hop SMT contracts, effects)
snc verify src/main.sn --strict --forbid-unsafe

# Run immediately via the production bytecode VM interpreter or quarantined sandbox
snc run src/main.sn --vm
snc run src/main.sn --sandbox --leak-fail

# Evaluate expressions or start the interactive REPL
snc eval "21 * 2"
snc repl

# Emit native executables (Windows PE32+, Linux Static ELF64, ARM64, macOS, WASM)
snc build src/main.sn --release -o out/my_app.exe
snc build src/main.sn --release --target elf64 -o out/my_app-linux
snc build src/main.sn --release --target wasm --wit -o out/my_app.wasm
```

## Programmatic API (Bun / Node.js / TypeScript)

`synapse-lang` exports typed helpers for build tools, test runners, and IDE integrations without performing any network I/O or filesystem writes:

```ts
import { resolveBinaryPath, runSnc, getSupportedPlatforms } from 'synapse-lang';

// Inspect supported platforms & resolved local native binary
console.info('Supported:', getSupportedPlatforms());
const { binPath, platformKey } = resolveBinaryPath();

// Execute snc synchronously with automatic Windows SSE2 offline fallback
const res = runSnc(['eval', '21 * 2'], { encoding: 'utf8' });
if (res.status === 0) {
  process.stdout.write(`Evaluated on ${platformKey}: ${res.stdout}`);
}
```

### Exported Functions

| Function | Signature | Description |
| --- | --- | --- |
| `resolveBinaryPath(options?)` | `({ platform?, arch? }) => { platformKey, binPath, fallbackPath }` | Resolves the prebuilt native binary path from installed `optionalDependencies`. |
| `runSnc(args?, options?)` | `(args, options) => SpawnSyncReturns` | Runs `snc` synchronously via `spawnSync`, falling back to `snc-sse2.exe` automatically on non-AVX2 Windows CPUs. |
| `getPlatformKey(platform?, arch?)` | `(platform?, arch?) => string` | Formats the `<platform>-<arch>` lookup key. |
| `getSupportedPlatforms()` | `() => string[]` | Lists all prebuilt target platforms (`win32-x64`, `linux-x64`). |

## Supply-Chain Security & Prebuilt Platforms

| Target | Package | Contents |
| --- | --- | --- |
| Windows x86-64 | `@minseok777/synapse-lang-win32-x64` | `snc.exe` (AVX2/FMA3) + `snc-sse2.exe` (0-VEX SSE2 baseline) |
| Linux x86-64 | `@minseok777/synapse-lang-linux-x64` | `snc` (Static PIE ELF64, 0% external libc dependency) |

- **Zero install scripts (`postinstall` = 0)**: Compatible with Bun's default security posture and strict corporate CI policies.
- **Zero runtime network access**: Works cleanly in offline and air-gapped environments.
- **Zero filesystem writes & zero environment sniffing**: Pure `require.resolve` + `spawnSync` launcher.
- **Clean stdio**: Never pollutes `stdout`, keeping `snc lsp`, `snc dap`, `snc vm-rpc`, and `snc check --json` machine-readable.

## Links

- **Official Website & Docs**: https://sn.minseok.online
- **Quickstart Guide**: https://sn.minseok.online/docs/tour
- **Production VM & Sandbox Docs**: https://sn.minseok.online/docs/vm-interpreter
- **8-Language Benchmarks**: https://sn.minseok.online/benchmarks
- **GitHub Repository**: https://github.com/synapse-sn/synapse-lang
- **GitHub Releases**: https://github.com/synapse-sn/synapse-lang/releases/latest
- **VS Code Extension**: `synapse-sn.synapse-snc`
- **Open VSX Extension**: `synapse-sn.synapse-lang`
