# KINO Language Support for VS Code

Syntax highlighting, bracket matching, comment toggling, and LSP configuration for `.kino` files.

## Local Installation

Symlink or copy this directory into your VS Code extensions folder:

- **macOS / Linux:**
  ```bash
  ln -s "$(pwd)/editors/vscode-kino" ~/.vscode/extensions/melati-network.kino-lang-0.3.0
  ```
- **Windows (PowerShell):**
  ```powershell
  Copy-Item -Recurse .\editors\vscode-kino "$env:USERPROFILE\.vscode\extensions\melati-network.kino-lang-0.3.0"
  ```

Restart VS Code and open any `.kino` file.

## Language Server (`kino-lsp`)

Build or download `kino-lsp` and place it on your `PATH` (or configure `kino.lsp.path` in VS Code settings):

```bash
cargo build --release -p kino-lsp
```

`kino-lsp` provides:
- Live diagnostics (`textDocument/publishDiagnostics`) for syntax, physical units, timeline overlaps/gaps, fidelity locks, and continuity errors
- Comment-preserving formatting (`textDocument/formatting`)
- Autocompletion (`textDocument/completion`) for keywords, units, fidelity modes, and camera rigs
- Hover docs (`textDocument/hover`)
