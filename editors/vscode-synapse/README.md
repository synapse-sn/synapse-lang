# Synapse Lang (`snc`) — Official VS Code Extension

**Official language support, 0-dependency LSP 3.0, and live breakpoint DAP debugger for [Synapse Lang (`snc`)](https://github.com/synapse-sn/synapse-lang) (`.sn` files).**

> **Disambiguation Notice:**  
> This extension is exclusively for **[Synapse Lang (`snc`) by `synapse-sn`](https://github.com/synapse-sn/synapse-lang)** — a zero-dependency, self-hosting systems programming language (`.sn`) featuring SSA-O3 native codegen, Zero-Lifetime Ownership v2, SMT contracts (`requires`/`ensures`/`effects`), and deterministic Q16.16 SNN primitives.  
> It is **NOT** affiliated with Microsoft Azure Synapse Analytics, quantum/DSL projects also named "Synapse-Lang", or unrelated extensions such as `xzdes.synapse-lang` or `synapse-lang.synapse-language`.

---

## Marketplace IDs

- **Visual Studio Code Marketplace:** `synapse-sn.synapse-snc`
- **Open VSX Registry (Cursor, Windsurf, VSCodium, etc.):** `synapse-sn.synapse-lang`
- **Source Repository & Compiler Releases:** https://github.com/synapse-sn/synapse-lang

---

## Features

- **Zero-Dependency Native LSP 3.0 (`snc lsp`)**
  - Connects directly to the `snc` compiler binary over stdio JSON-RPC 2.0 (zero npm runtime dependencies).
  - Real-time diagnostics, hover type/contract info, go-to-definition, workspace cross-file references & rename (with sibling `use` auto-indexing), signature help (`(`, `,`), full semantic token highlighting, completion, type-inferred inlay hints, executable WorkspaceEdit Quick Fixes (auto-import & `L02` `mut` cleanup), official `snc fmt` formatting (`textDocument/formatting` / `Shift+Alt+F`), and `snc lint` (`L01`–`L05`).
- **Live Breakpoint DAP Debugger (`snc dap`)**
  - Line-level breakpoints, `next` / `stepIn` / `continue` stepping, call stack trace, live local variable inspection, and expression evaluation backed by `snc_vm`.
- **Syntax Highlighting & Snippets (`.sn`)**
  - Full TextMate grammar and snippets for `fn`, `pub`, `struct`, `enum`, `trait`, `impl`, `let own`, `region`, `requires` / `ensures` / `invariant` / `effects`, `macro_rules!`, `async` / `await`, and Q16.16 SNN built-ins.
- **One-Click Compiler Commands**
  - Strict Micro-TCB static verification (`--strict --forbid-unsafe`), native `--release` build, sandboxed bytecode VM execution (`--vm --sandbox --leak-fail`), and LSP server restart.

---

## Quick Start

1. **Install the `snc` compiler**
   - Download the standalone `snc.exe` binary (no Rust, Cargo, LLVM, or MSVC required) from [GitHub Releases](https://github.com/synapse-sn/synapse-lang/releases).
   - Place `snc` on your `PATH`, or configure `synapse.sncPath` in VS Code Settings.
2. **Install this extension**
   - **VS Code:** Search `Synapse Lang (snc)` (`synapse-sn.synapse-snc`) or run:
     ```bash
     code --install-extension synapse-sn.synapse-snc
     ```
   - **Open VSX (VSCodium / Cursor / Windsurf):** Install `synapse-sn.synapse-lang`.
3. **Open any `.sn` file**
   - Syntax highlighting, `snc lsp` diagnostics, and `snc dap` debugging activate automatically.

---

## Commands

Open the Command Palette (`Ctrl+Shift+P` / `Cmd+Shift+P`) and run:

| Command ID | Description |
| :--- | :--- |
| `synapse.verifyStrict` | Run strict Micro-TCB verification (`snc verify <file> --strict --forbid-unsafe`) |
| `synapse.buildRelease` | Build optimized native release binary (`snc build <file> --release`) |
| `synapse.runVm` | Run instantly in sandboxed bytecode VM (`snc run <file> --vm --sandbox --leak-fail`) |
| `synapse.formatFile` | Format `.sn` source canonically with `snc fmt` (fail-closed) |
| `synapse.lintFile` | Run static linter (`snc lint <file>`, `L01`–`L05`) |
| `synapse.lintFixFile` | Apply safe fail-closed lint autofixes (`snc lint --fix <file>`) |
| `synapse.boxRunVm` | Run in ultra-lightweight isolated VM container (`snc box run --vm --leak-fail`) |
| `synapse.restartLsp` | Restart the embedded `snc lsp` language server |

---

## Extension Settings

| Setting | Type | Default | Description |
| :--- | :---: | :---: | :--- |
| `synapse.sncPath` | `string` | `"snc"` | Path to the `snc` compiler executable (e.g. `bin/snc.exe` or `snc` on `PATH`) |
| `synapse.enableLsp` | `boolean` | `true` | Enable the built-in 0-Dep LSP 3.0 server (`snc lsp`) |

---

## Debugging (`launch.json`)

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "type": "synapse",
      "request": "launch",
      "name": "Synapse: Debug current .sn file (snc dap)",
      "program": "${file}"
    }
  ]
}
```

---

## 한국어 안내 (Korean Overview)

> **동명 프로젝트 구분 안내:**  
> 이 확장은 **[`synapse-sn/synapse-lang`](https://github.com/synapse-sn/synapse-lang) (컴파일러 `snc`, 확장자 `.sn`)** 전용 공식 확장입니다.  
> Microsoft Azure Synapse Analytics나 동명의 다른 언어/확장(`xzdes.synapse-lang`, `synapse-lang.synapse-language` 등)과는 완전히 별개의 프로젝트입니다.

- **핵심 기능**: 0-Dep 내장 `snc lsp` (진단·호버·정의·크로스파일 참조/리네임·인레이 힌트·코드 액션), `snc dap` 라이브 브레이크포인트 디버거, `.sn` 구문 강조 및 스니펫, 원클릭 `--strict --forbid-unsafe` 검증·`--release` 빌드·샌드박스 VM 실행.
- **마켓플레이스 ID**:
  - VS Code 공식 마켓플레이스: `synapse-sn.synapse-snc`
  - Open VSX Registry: `synapse-sn.synapse-lang`
- **사전 준비**: [GitHub Releases](https://github.com/synapse-sn/synapse-lang/releases)에서 `snc` 바이너리를 내려받아 `PATH`에 등록하거나 설정의 `synapse.sncPath`에 경로를 지정하세요.

---

## License

MIT License — see [LICENSE.txt](./LICENSE.txt).
