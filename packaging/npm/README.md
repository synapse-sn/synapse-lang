# Synapse Lang (`snc`)

Zero-dependency, self-hosting systems programming language compiler (`snc`) packaged for Bun and Node.js ecosystems.

> **Disambiguation**: This package distributes **Synapse Lang** (`synapse-sn/synapse-lang`, `.sn` files, compiler `snc`). It is **not affiliated with** Microsoft Azure Synapse Analytics or unrelated projects.

## Install

```bash
# Global install with Bun (recommended)
bun add -g synapse-lang

# Or run directly without installing
bunx synapse-lang --version
```

After global installation, the `snc` command is available directly:

```bash
snc --version
snc init my_app
snc verify my_app/src/main.sn --strict --forbid-unsafe
snc build my_app/src/main.sn --release -o my_app.exe
```

## Security & Platform Support

- **Zero npm dependencies**: Uses only built-in Node/Bun standard modules.
- **Mandatory SHA-256 verification**: Downloads official GitHub Release native binaries (`snc.exe`, `snc-sse2.exe`, `snc-linux-x86_64`) and verifies exact SHA-256 digests before caching and executing.
- **Automatic SSE2 fallback**: On Windows x64 CPUs without AVX2/FMA3, automatically falls back to `snc-sse2.exe` (or force with `SYNAPSE_CPU=sse2`).
- **Clean stdio**: Never writes download logs to `stdout`, keeping `snc lsp`, `snc dap`, and `snc eval --json` output intact.

## Environment Variables

- `SYNAPSE_CPU=sse2`: Force the 0-VEX SSE2 baseline binary on Windows x64.
- `SYNAPSE_SNC_PATH=/path/to/snc`: Override the binary path with a local build.
- `SYNAPSE_CACHE_DIR=/custom/dir`: Customize the verified binary cache directory.

## Links

- **GitHub**: https://github.com/synapse-sn/synapse-lang
- **Releases**: https://github.com/synapse-sn/synapse-lang/releases/latest
- **VS Code Extension**: `synapse-sn.synapse-snc`
- **Open VSX Extension**: `synapse-sn.synapse-lang`
