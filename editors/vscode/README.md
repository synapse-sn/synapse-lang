# Synapse Lang (`.sn`) VS Code Extension

Zero-dependency VS Code language extension backed directly by the self-hosted `snc lsp` server (`lang/selfhost/snc_lsp.sn`).

## Features
- Full TextMate syntax highlighting for `.sn` (including `Tainted<T>`, `Secret<T>`, `Trusted<T>`, `effects`, `requires`, `ensures`, `region`, `trait`, `impl`, `match`).
- Real-time diagnostics (syntax, static types, CaMeL security, ownership/borrowing, SMT contracts).
- Hover info, Go-to-Definition, Auto-Completion, and Document Outline (`documentSymbol`).

## Local Installation (Zero `npm install`)
Copy or symlink `lang/editors/vscode` into your VS Code extensions directory:

- **Windows (PowerShell)**:
  ```powershell
  Copy-Item -Recurse lang\editors\vscode "$env:USERPROFILE\.vscode\extensions\synapse-lang-1.4.0"
  ```
- **Linux / macOS**:
  ```bash
  ln -s "$(pwd)/lang/editors/vscode" "$HOME/.vscode/extensions/synapse-lang-1.4.0"
  ```

Reload VS Code and open any `.sn` file. Configure `synapse.sncPath` in Settings if `snc` is not on your `PATH` or inside `lang/bin/`.
