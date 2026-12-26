# Synapse Lang (`snc`)

Zero-dependency, self-hosting systems programming language uniting a native AOT compiler and a production bytecode VM interpreter (`--vm` / `--sandbox`) inside a single binary.

> **Disambiguation**: This package distributes **Synapse Lang** (`synapse-sn/synapse-lang`, `.sn` files, compiler `snc`). It is **not affiliated with** Microsoft Azure Synapse Analytics or unrelated projects.

## Install

```bash
# Global install with Bun (zero postinstall scripts, instant offline binary resolution)
bun add -g synapse-lang

# Or run directly without installing
bunx synapse-lang --version
```

After global installation, the `snc` command is available directly:

```bash
snc --version
snc init my_app
snc verify my_app/src/main.sn --strict --forbid-unsafe
snc run my_app/src/main.sn --vm
snc build my_app/src/main.sn --release -o my_app.exe
```

## Supply-Chain Security & Architecture

- **Zero install scripts (`postinstall` = 0)**: Uses standard platform-specific `optionalDependencies` (`@minseok777/synapse-lang-win32-x64`, `@minseok777/synapse-lang-linux-x64`) — identical to `esbuild`, `biome`, and `swc`.
- **Zero runtime network access**: Prebuilt verified binaries are packaged directly into the matching platform package. Works cleanly in offline and air-gapped environments.
- **Automatic offline SSE2 fallback**: On Windows x64 CPUs without AVX2/FMA3, automatically switches to the bundled 0-VEX `snc-sse2.exe` without touching the network.
- **Clean stdio**: Never pollutes `stdout`, keeping `snc lsp`, `snc dap`, and `snc eval --json` pipelines intact.

## Links

- **Official Website & Docs**: https://sn.minseok.online
- **GitHub**: https://github.com/synapse-sn/synapse-lang
- **Releases**: https://github.com/synapse-sn/synapse-lang/releases/latest
- **VS Code Extension**: `synapse-sn.synapse-snc`
- **Open VSX Extension**: `synapse-sn.synapse-lang`
