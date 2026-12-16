# Documentation images

[Contributing](../contributing.md) / Documentation images

## Real terminal captures

| Image | Example | Size |
| --- | --- | --- |
| `showcase.png` | API workbench (`showcase`) | 100 × 38 |
| `starter.png` | Modal profile editor (`starter`) | 60 × 14 |
| `playground.png` and `help.png` | `playground` | 120 × 34 |

Terminal sizes are in columns × rows. The driver runs `playground --rows 24`
to capture both the playground and its help view.

Use the prebuilt examples from the [terminal checks](../testing.md) in the
development shell. Run from the repository root. The driver prints each
executable's path and SHA-256 hash, starts it in a disposable home and checks
the decoded terminal text with pyte. Omit the output directory to check the
views without Pillow or fonts.

```sh
examples="${CARGO_TARGET_DIR:-target}/debug/examples"
python3 -B tools/capture_docs.py --binary-dir "$examples"
```

For repeatable images, point `MYR_CAPTURE_FONT_DIR` at the directory containing
these four DejaVu Sans Mono 2.37 files. The renderer uses them directly.

- `DejaVuSansMono.ttf`
- `DejaVuSansMono-Bold.ttf`
- `DejaVuSansMono-Oblique.ttf`
- `DejaVuSansMono-BoldOblique.ttf`

```sh
export MYR_CAPTURE_FONT_DIR=/path/to/dejavu/ttf
images=$(mktemp -d) &&
  python3 -B tools/capture_docs.py "$images" --binary-dir "$examples"
```

The output directory must be new or empty and outside the checkout. Add
`--example starter`, `--example showcase` or `--example playground` to run
one example. Playground also captures its focused help.

Pillow renders the actual synthetic terminal cells at 3× with the harness
palette. With the variable unset, local previews use Menlo or Pillow's
default font. Compare each PNG with its decoded `.txt` file at reading size.
Check the workbench controls, the unsaved team in Insert mode, the table
cursor and the help filter. Copy only reviewed PNGs here. Keep text and
logs outside the repository and leave the cells and pixels unedited.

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
