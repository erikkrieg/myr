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

Run from the repository root in the pinned [development shell](../contributing.md).
The driver starts each executable in a disposable home and decodes its terminal
output with `vt100`. Check the views alone or also write the PNGs and text.

```sh
just test-ui docs
images=$(mktemp -d) && just capture "$images"
```

The capture directory must be new or empty and outside the checkout.
The shell provides `resvg` and sets `MYR_CAPTURE_FONT_DIR` to the pinned
DejaVu Sans Mono family. The renderer uses its regular, bold, oblique and
bold oblique faces at 3× with system fonts disabled.

Compare each PNG with its decoded `.txt` file at reading size.
Check the workbench controls, the unsaved team in Insert mode, the table
cursor and the help filter. Copy only reviewed PNGs here. Keep text and
logs outside the repository and leave the cells and pixels unedited.

## Theme previews

Capture all built-in palettes, monochrome output and the live theme change.

```sh
themes=$(mktemp -d) && just capture "$themes" themes
```

Use `just test-ui themes` for the same [terminal checks](../testing.md)
without image files. The showcase accepts `--user-config PATH`. The layout
playground also watches that file and its selected theme file while running.

## Concept illustration

`screen-anatomy.svg` is a hand-authored architecture diagram. Its colors identify screen, pane, widget, and application responsibilities.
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
