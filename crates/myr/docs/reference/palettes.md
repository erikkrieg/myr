# Theme palette reference

[Documentation](../guide.md) / Reference / Palettes

Every Myr theme supplies the same **14 colors**. Widgets use these shared meanings;
custom themes work across applications without adding widget-specific color names.
For selection, custom files and live preview, see [Choose or create a theme](../recipes/themes.md).

<details>
<summary>Table of contents</summary>

- [Built-in palettes](#built-in-palettes)
- [Where each color is used](#where-each-color-is-used)
- [Exact values](#exact-values)
- [Accepted color values](#accepted-color-values)
- [Colors, styles and gradients](#colors-styles-and-gradients)

</details>

## Built-in palettes

| Theme | Surface | Character |
| --- | --- | --- |
| `terminal` (default) | Your terminal's background | Terminal text and ANSI colors; fixed dark focus background |
| `lavender` | Dark plum | Pink accents, lavender charts |
| `slate` | Dark blue-gray | Cyan accents, blue charts |
| `paper` | Warm light | Dark text, purple accents |

![Palette swatches for all fourteen colors in Terminal, Lavender, Slate and Paper, with text, selection, status, chart and JSON5 samples.](../../../../docs/assets/palettes.svg)

These are color illustrations, not terminal screenshots. Swatches show raw colors;
Myr also applies dim emphasis to `muted` and bold emphasis to selected items.
**Terminal swatches are illustrative:** ANSI and `default` colors follow your
terminal's palette. RGB colors, including Terminal's `focus`, have fixed values.

## Where each color is used

| Configuration key | Concrete UI example | Rust access |
| --- | --- | --- |
| `text` | A record's name or the value typed into an input | `palette.text`; `Role::Text` inherits the base foreground |
| `background` | The surface behind a pane's content, including floating panes | `palette.background`; `Theme::base_style()` |
| `muted` | A command description, field label or unfocused pane border | `palette.muted`; `Role::Muted` adds dim |
| `accent` | The focused pane's border/title, a `:` prompt or scroll thumb | `palette.accent`; `Role::Accent` |
| `positive` | A **Saved** result or a value with positive meaning | `palette.positive`; `Role::Positive` |
| `negative` | A **Failed** result or a value with negative meaning | `palette.negative`; `Role::Negative` |
| `warning` | A retry warning or an incomplete result needing attention | `palette.warning`; `Role::Warning` |
| `chart` | A time-series line or bar-chart marks | `palette.chart`; `Role::Chart` |
| `busy` | The spinner beside **Loading** or **Saving** | `palette.busy`; `Role::Busy` |
| `focus` | The background behind the selected table row or select option | `palette.focus`; `Theme::cursor()` |
| `codeKey` | `name` in `{ name: 'Ada' }` | `palette.code_key`; `Role::CodeKey` |
| `codeString` | `'Ada'` in `{ name: 'Ada' }` | `palette.code_string`; `Role::CodeString` |
| `codeNumber` | `42` in `{ count: 42 }` | `palette.code_number`; `Role::CodeNumber` |
| `codeLiteral` | `true`, `false` or `null` in JSON5 content | `palette.code_literal`; `Role::CodeLiteral` |

The four code roles require the `json5` feature. Comments and punctuation use
`Muted`; they do not have separate palette colors. These roles style Myr's JSON5
viewer. Your editor's own colorscheme controls [Neovim highlighting](../../../../docs/neovim.md).

## Exact values

Names below are ANSI colors; `default` means the terminal's default for that
foreground/background channel. Each column is a complete palette before overrides.
A custom theme inherits omitted colors from its built-in `base` (default: `terminal`).

<!-- Generated region and palettes.svg: crates/myr-layout/examples/palette_docs.rs. -->
<!-- BEGIN GENERATED PALETTE VALUES -->

| Key | `terminal` | `lavender` | `slate` | `paper` |
| --- | --- | --- | --- | --- |
| `text` | `default` | `#e6e0f0` | `#e1e9f2` | `#292b38` |
| `background` | `default` | `#181622` | `#17212d` | `#f5f1e9` |
| `muted` | `default` | `#c1b7d0` | `#afbfce` | `#626273` |
| `accent` | `magenta` | `#f080cb` | `#75c8e7` | `#6e43a3` |
| `positive` | `green` | `#7cdda4` | `#8bd6ab` | `#226b42` |
| `negative` | `red` | `#ff8292` | `#f18c9c` | `#b22d49` |
| `warning` | `yellow` | `#f2cd86` | `#edc78d` | `#895700` |
| `chart` | `blue` | `#b9a0f3` | `#8aaff1` | `#315ea8` |
| `busy` | `blue` | `#b9a0f3` | `#75c8e7` | `#6e43a3` |
| `focus` | `#2b273f` | `#353047` | `#2c4054` | `#ded7eb` |
| `codeKey` | `cyan` | `#a1dce6` | `#75c8e7` | `#226375` |
| `codeString` | `green` | `#9bd8ad` | `#8bd6ab` | `#35632f` |
| `codeNumber` | `yellow` | `#eac28a` | `#edc78d` | `#85511f` |
| `codeLiteral` | `magenta` | `#d7a6ef` | `#c8aceb` | `#804c9f` |
<!-- END GENERATED PALETTE VALUES -->

## Accepted color values

| Value | Example | Meaning |
| --- | --- | --- |
| Six-digit RGB hex | `'#e7a0d6'` | Explicit red, green and blue channels |
| ANSI name | `'magenta'` | One of the terminal's named colors |
| Terminal default | `'default'` | Inherit the terminal foreground/background |
| Integer from 0 to 255 | `177` or `0xb1` | Indexed terminal color |

ANSI names are case-sensitive: `black`, `red`, `green`, `yellow`, `blue`,
`magenta`, `cyan`, `gray`, `darkGray`, `lightRed`, `lightGreen`, `lightYellow`,
`lightBlue`, `lightMagenta`, `lightCyan`, and `white`.

Unknown color keys, invalid values and a `base` that is not a built-in theme
produce configuration errors. Theme names are case-sensitive; custom names cannot
replace built-in names. See [custom palette configuration](../recipes/themes.md#customize-a-palette).

## Colors, styles and gradients

- **Emphasis:** `Strong` adds bold without changing the foreground. `Keybind` uses
  bold `text` and clears dim. Neither adds a palette color.
- **Focus:** `accent` identifies a focused pane; `focus` fills a selected item.
  Semantic colors can remain visible within the selected row.
- **Monochrome:** `NO_COLOR` disables palette colors when passed through the theme's
  color setting. Myr retains bold/dim distinctions and its black-on-white cursor.
- **Gradients:** widgets can derive intermediate colors from any two palette entries.
  Two RGB endpoints interpolate smoothly; ANSI, indexed and default endpoints use
  the nearest endpoint. Gradients introduce no additional theme keys.

Use the [gradient recipe](../recipes/themes.md#use-gradients-in-custom-widgets) for
horizontal, vertical and value-based rendering. Select colors from the active view
on each draw so custom widgets follow live theme previews. Readable labels should
remain independent of a gradient; arbitrary color pairs do not guarantee contrast.
