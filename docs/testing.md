# Validation

[Contributing](contributing.md) / Validation

Use the pinned Nix shell. Finish a coherent edit batch before validation, run Cargo
commands serially, and do not repeat passing checks without a relevant change.

- `just check`: formatting, Clippy, minimal-feature compilation, all Rust tests,
  examples, syntax, LSP and synthetic terminal workflows.
- `just test-syntax`: headless token assertions and one real Neovim terminal.
- `just test-lsp`: stdio protocol regression and Neovim client integration;
  build `myr-lsp` first with `just build`.
- `just test-ui-layout --workflow neovim-editor --width 120`: config-editing flow.
- The playground/background/layout runners accept `--list`, `--workflow`, `--width`,
  `--color` and `--artifacts`. Build required examples once, then reuse them.

Use unit tests for parser/command logic, Buffer for widgets, TestBackend for
composition, and PTYs for runtime behavior. Inspect captures for appearance changes.
Only synthetic fixtures belong here. Never import application state into tests.
