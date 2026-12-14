# Documentation images

[Contributing](../contributing.md) / Documentation images

## Real terminal captures

| Image | Runnable example | Terminal size |
| --- | --- | --- |
| `showcase.png` | API workbench (`showcase`) | 100 × 38 |
| `starter.png` | Modal profile editor (`starter`) | 60 × 14 |
| `playground.png`, `help.png` | `playground --rows 24` | 120 × 34 |

All examples use synthetic records. The shared PTY harness decodes
actual terminal output with pyte, then renders the resulting styled cells with
Pillow. The palette is the harness's reference palette; a user's ANSI palette may differ.
No UI content is redrawn by hand and no personal application data is used.

From the repository root:

```sh
nix develop
cargo build --locked -p myr --all-features --example starter --example playground --example showcase
python3 -B tools/capture_docs.py "$(mktemp -d)" --binary-dir "${CARGO_TARGET_DIR:-target}/debug/examples"
```

The script captures the workbench, exercises selection, form saving and log filtering,
then captures the playground, opens contextual help, and exercises Normal/Insert/Command
modes and applying values in the starter.
It writes PNGs and decoded text outside the repository. Inspect the PNGs before
copying selected images here; do not commit raw terminal traces or test artifacts.

To update just the starter, build and capture only that example:

```sh
cargo build --locked -p myr --features layout-config --example starter
python3 -B tools/capture_docs.py "$(mktemp -d)" --binary-dir "${CARGO_TARGET_DIR:-target}/debug/examples" --example starter
```

The checked-in images render at 3× resolution on macOS with Menlo's actual regular,
bold, italic and bold-italic faces. The renderer joins terminal box/block glyphs at
cell boundaries. Other systems use its font fallback. Keep source examples and the capture script
as the reproducible inputs; screenshots need regeneration only when their UI changes.

## Theme previews

Build the two theme-aware examples once, then capture all built-in palettes and
exercise live palette-file updates, invalid-file recovery, and monochrome output:

```sh
cargo build --locked -p myr --features layout-config,json5 --example showcase --example layout
python3 -B crates/myr/tests/themes_pty.py --artifacts "$(mktemp -d)" --binary-dir "${CARGO_TARGET_DIR:-target}/debug/examples"
```

The same suite runs without screenshots in `just check`. The showcase accepts
`--user-config PATH`; the layout playground also watches that file and its selected
theme file while running.

## Concept illustration

`screen-anatomy.svg` is a hand-authored, labeled architecture diagram—not a TUI
screenshot. Its colors identify screen, pane, widget, and application responsibilities.
Labels carry the same meaning without relying on color. Edit the SVG source directly.

## Generated palette reference

`palettes.svg` and `accents.svg` are labeled color illustrations, not terminal
screenshots. The
`palette_docs` Rust example reads `BuiltinTheme::ALL` and `BuiltinTheme::palette()`
to generate the swatches, normal/selected accent comparisons, and marked value
and contrast tables in the
[palette reference](../../crates/myr/docs/reference/palettes.md). Usage examples and
explanations remain authored. ANSI/default swatches use an illustrative terminal
palette; their labels retain the actual configured values.

From the repository root, inside the development shell:

```sh
just docs-palettes
just check-palettes
```

The check compares generated output without writing files and fails on drift.
`just check` also checks these artifacts after building the examples. Update the
Rust palette definitions, regenerate, and inspect the rendered page at normal
reading width. Do not hand-edit generated values or the SVG.
