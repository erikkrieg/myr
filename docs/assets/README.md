# Documentation images

## Real terminal captures

`playground.png` and `help.png` come from the running `playground` example at
120 × 34 terminal cells with 24 synthetic records. The shared PTY harness decodes
actual terminal output with pyte, then renders the resulting styled cells with
Pillow. The palette is the harness's reference palette; a user's ANSI palette may differ.
No UI content is redrawn by hand and no personal application data is used.

From the repository root:

```sh
nix develop
cargo build --locked -p myr --all-features --example starter --example playground
python3 -B tools/capture_docs.py /tmp/myr-doc-captures
```

The script captures the main screen, opens contextual help, and checks the starter.
It writes PNGs and decoded text outside the repository. Inspect the PNGs before
copying selected images here; do not commit raw terminal traces or test artifacts.

The checked-in images were captured on macOS with the harness's Menlo font.
Other systems use its font fallback. Keep source examples and the capture script
as the reproducible inputs; screenshots need regeneration only when their UI changes.

## Concept illustration

`screen-anatomy.svg` is a hand-authored, labeled architecture diagram—not a TUI
screenshot. Its colors identify screen, pane, widget, and application responsibilities.
Labels carry the same meaning without relying on color. Edit the SVG source directly.
