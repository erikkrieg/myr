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

Use unit tests for parser/command logic, Buffer for widgets, TestBackend for
composition, and PTYs for runtime behavior. Inspect captures for appearance changes.
Only synthetic fixtures belong here. Never import application state into tests.

## Run the headless terminal gate

Start from a clean checkout. Use Python with assertions enabled and `-B`
to leave no bytecode. Check the session tests as well as the journeys.
The tests simulate startup and restoration failures and exercise cleanup of
blocked children and children that outlive their supervisor. On Ctrl+C or
SIGTERM, the runner asks the active driver to stop and waits up to eight
seconds before forcing it to exit. Each session reaps its own process
group and removes its temporary home.

```sh
test -z "$(git status --porcelain --untracked-files=all)" || exit 1
python3 -B -m unittest discover -s test_support || exit 1
```

Build once with `just build` if the examples are missing. Run all drivers with
`python3 -B tools/check_terminal.py` or run the individual commands below. For the pointer
fixture, keep the exact executable emitted by the all-features interaction
test build. Reuse its JSON output if that build has already run.

```sh
run=$(mktemp -d)
examples="${CARGO_TARGET_DIR:-target}/debug/examples"
cargo test --locked -p myr --all-features --test interaction --no-run \
  --message-format=json > "$run/interaction.jsonl"
pointer=$(python3 -B - "$run/interaction.jsonl" <<'PY'
import json, sys
with open(sys.argv[1]) as report:
    (binary,) = (m["executable"] for m in map(json.loads, report)
                 if m.get("executable") and m["target"]["name"] == "interaction")
print(binary)
PY
)
python3 -B crates/myr/tests/pointer_pty.py "$pointer" || exit 1
for example in playground background shared-data flow layout directory; do
  driver=$(printf '%s' "$example" | tr '-' '_')
  python3 -B "crates/myr/tests/${driver}_pty.py" "$examples/$example" || exit 1
done
python3 -B crates/myr/tests/themes_pty.py --binary-dir "$examples" || exit 1
test -z "$(git status --porcelain --untracked-files=all)"
```

The drivers print resolved executable paths and SHA-256 digests. Each
session gets disposable home and working directories, a 120-second limit
and a 16 MiB output limit. Failures include the last decoded screen on
stderr. Ordinary runs need no system fonts or screenshot destination.

## Repeat a focused check

The six example drivers in the loop support `--list`, `--workflow`, `--width`
and `--color`. Listing needs no binary. Omit the selectors to run every
registered case. Use `--timings` with a new external file for a JSON record
of the selected cases, executable, digest and timings, including a failed case.

```sh
python3 -B crates/myr/tests/playground_pty.py "$examples/playground" \
  --workflow screen-navigation --workflow command-names --workflow column-sort \
  --width 80 --color plain --timings "$run/plain.json"
python3 -B crates/myr/tests/playground_pty.py "$examples/playground" --workflow panes
```

For [retained configuration](../crates/myr/docs/recipes/configuration.md#reload-without-losing-a-draft),
prepare each widget with `ResolvedScreen::prepare_widget` before `ScreenSession::refresh`,
then configure the same widgets and publish. Make a later visit reject its settings.
Check the first widget, pending input, focus, bindings and palette before another
poll or redraw. Test a successful retry using the same visits.

The shared-data journey exercises blocked navigation, Forward, a failed save
and discard. The background journey checks the updated record list and the
original editor's confirmation. Run both at 120 columns in color and 80 in
monochrome with the example binaries built above.

```sh
cargo test --locked -p myr --all-features --example shared-data --example background
python3 -B crates/myr/tests/shared_data_pty.py "$examples/shared-data" --workflow sharing
python3 -B crates/myr/tests/background_pty.py "$examples/background" --workflow background
```

Compare retained memory with unlimited and bounded screen history using
`cargo test --locked -p myr --all-features --test interaction screens:: -- --nocapture`.
The test counts live 4 KiB payloads at 100, 1,000 and 5,000 visits, including
a protected draft outside the limit. It checks release on branching and
router drop. Counts exclude allocator overhead and other process memory.

Flow covers expansion,
activation, clipboard content, diversion before the queue, host Back, pointer
hits and terminal restoration at 80 and 120 columns.

## Inspect captures separately

Choose a new or empty disposable directory outside the checkout for each
capture run. These commands reuse the temporary directory above.

```sh
python3 -B crates/myr/tests/flow_pty.py "$examples/flow" --artifacts "$run/flow"
python3 -B tools/capture_docs.py "$run/docs" --binary-dir "$examples"
```

Inspect the PNGs and decoded text at both widths. Follow the
[documentation image workflow](assets/README.md) to copy only reviewed
images into the documentation. Keep timings and terminal logs external.
