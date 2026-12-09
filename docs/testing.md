# Validation

[Contributing](contributing.md) / Validation

Use the pinned Nix shell. Finish a coherent edit batch before validation, run Cargo
commands serially, and do not repeat passing checks without a relevant change.

- `just check`: formatting, Clippy, minimal-feature compilation, all Rust tests,
  examples, syntax, LSP and synthetic terminal workflows.
- `just test-syntax`: headless token assertions and one real Neovim terminal.
- `just test-lsp`: stdio protocol regression and Neovim client integration;
  build `myr-lsp` first with `just build`.
- `just test-ui-layout --workflow application`: startup choice, live settings, invalid reload, and scoped sync-back.
- `just test-ui-layout --workflow panes`: omitted-pane discovery, retained drafts, resizing, and unchanged history.
- `just test-ui-layout --workflow screen-floating`: Rust/file optional floats, live grid↔float edits, draft retention, and invalid reload.
- `just test-ui-layout --workflow spans`: flat spans, scoped editing, resizing, and retained pane state.
- `just test-ui-layout --workflow neovim-editor --width 120`: config-editing flow.
- The playground/background/shared-data/layout runners accept `--list`, `--workflow`, `--width`,
  `--color` and `--artifacts`. Build required examples once, then reuse them.

Use unit tests for parser/command logic, Buffer for widgets, TestBackend for
composition, and PTYs for runtime behavior. Inspect captures for appearance changes.
Only synthetic fixtures belong here. Never import application state into tests.

For shared data, run `cargo test --locked -p myr --all-features --example shared-data`
for service, query, draft-routing, and view-retention cases. Build that example once,
then run `python3 -B crates/myr/tests/shared_data_pty.py` for the two real-terminal
journeys (120 columns in color, 80 in monochrome).

For the Flow widget, build its processing example and run the terminal cases.

```sh
cargo build --locked -p myr --features layout-config --example flow
python3 crates/myr/tests/flow_pty.py
```

Its 80- and 120-column cases exercise expansion, activation, focused clipboard
content, jobs diverted before the queue, host Back, pointer hits, and terminal
restoration. Use `--artifacts /tmp/myr-flow` to
capture the real terminal output for visual review.
