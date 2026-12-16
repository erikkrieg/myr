# Theme palette reference

[Documentation](../guide.md) / Reference / Palettes

Every Myr theme supplies the same **16 colors**, including four general-purpose accents.
Apps choose what the accents represent;
custom themes work across applications without adding widget-specific color names.
For selection, custom files and live preview, see [Choose or create a theme](../recipes/themes.md).

<details>
<summary>Table of contents</summary>

- [Built-in palettes](#built-in-palettes)
- [Four accents](#four-accents)
- [Upstream palettes and adaptations](#upstream-palettes-and-adaptations)
- [Where each color is used](#where-each-color-is-used)
- [Exact values](#exact-values)
- [Accepted color values](#accepted-color-values)
- [Colors, styles and gradients](#colors-styles-and-gradients)

</details>

## Built-in palettes

| Theme | Surface | Character |
| --- | --- | --- |
| `terminal` (default) | Your terminal's background | Terminal text and ANSI colors; fixed dark focus background |
| `lavender` | Dark plum | Pink, lavender, teal and gold accents |
| `slate` | Dark blue-gray | Cyan, blue, lavender and peach accents |
| `paper` | Warm light | Dark text; purple, blue, teal and rust accents |
| `catppuccin-mocha` | Dark blue-purple | Mauve, blue, teal and peach pastels |
| `catppuccin-latte` | Cool light | Darkened mauve, blue, teal and peach for text contrast |
| `dracula` | Dark blue-gray | Vivid purple, cyan, pink and orange |

Choose any name in `:theme`, or set it directly:

```text
app { theme: 'catppuccin-mocha' }
```

<details>
<summary>All 16 colors: swatches and usage samples</summary>

![All sixteen palette colors in each of the seven built-in themes, with text, selection, status, accent and JSON5 samples.](../../../../docs/assets/palettes.svg)

</details>

These are color illustrations, not terminal screenshots. Swatches show raw colors;
Myr also applies dim emphasis to `muted` and bold emphasis to selected items.
**Terminal swatches are illustrative:** ANSI and `default` colors follow your
terminal's palette. RGB colors, including Terminal's `focus`, have fixed values.

## Four accents

![Four accents in each theme, shown side by side on the normal and selected-row backgrounds.](../../../../docs/assets/accents.svg)

`accent`, `accent2`, `accent3` and `accent4` have no domain meaning. Use them for
categories, identities, chart series or other distinctions in your app. Myr also
uses the primary `accent` for focus borders and prompts. Status colors such as
`positive`, `negative` and `warning` retain their meanings.

Every accent in the **six RGB built-in themes** has at least **4.5:1 contrast**
against both `background` and `focus`. This uses the
[W3C normal-text contrast target](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html).
It measures foreground/background contrast, not how well two accents can be told
apart; keep labels alongside color distinctions.

> [!NOTE]
> Custom themes with lower measurable contrast **warn and remain selectable**.
> The theme picker shows the weakest pair; CLI, LSP and configuration reloads
> report the affected pairs. ANSI, indexed and `default` colors are controlled by
> the terminal and cannot be measured from the theme alone.

## Upstream palettes and adaptations

[Catppuccin](https://github.com/catppuccin/palette) and
[Dracula Classic](https://draculatheme.com/spec) provide the source palettes.
Myr maps them onto its shared color roles. Accents can share a color with syntax
or status roles; they remain available for app-defined uses.

| Theme | Mapping and contrast adaptations |
| --- | --- |
| Mocha | Upstream colors: Base background, Surface 0 focus; Mauve, Blue, Teal and Peach accents. |
| Latte | Upstream Base background and Crust focus. Mauve, Blue, Teal, Peach, Green, Red and Yellow are darkened at the same HSL hue/saturation until text contrast exceeds 4.6:1 on both surfaces. Status and syntax roles use those darker colors too. Text and Subtext 1 remain unchanged. |
| Dracula | Upstream Classic foreground colors. Muted uses Foreground because Myr adds dim emphasis. Focus uses the upstream opaque current-line fallback (`#353747`), because the original selection background (`#44475a`) gives purple and pink less than 4.5:1 contrast. |

Latte is a contrast-adapted palette, rather than an exact copy of its upstream
foreground values. The [exact values](#exact-values) and measured accent ratios
below show what Myr renders. The contrast target applies to the four accents;
it is not a guarantee for every status or syntax color, terminal dimming or gradient.

Both source palettes use the MIT license; see the
[Catppuccin notice](../../../myr-layout/licenses/Catppuccin.txt) and
[Dracula notice](../../../myr-layout/licenses/Dracula.txt).

## Where each color is used

Match the setting to its Rust field and the role or method that uses it.

| Key | In the UI and in Rust |
| --- | --- |
| `text` | A record's name or the value typed into an input. `palette.text` · `Role::Text` inherits the base foreground |
| `background` | The surface behind a pane's content, including floating panes. `palette.background` · `Theme::base_style()` |
| `muted` | A command description, field label or unfocused pane border. `palette.muted` · `Role::Muted` adds dim |
| `accent` | The focused pane's border/title, a `:` prompt or scroll thumb. `palette.accent` · `Role::Accent` |
| `accent2` | An app-selected category or series. `palette.accent2` · `Role::Accent2` |
| `accent3` | Another category or identity. `palette.accent3` · `Role::Accent3` |
| `accent4` | A fourth accent for app-defined emphasis. `palette.accent4` · `Role::Accent4` |
| `positive` | A **Saved** result or a value with positive meaning. `palette.positive` · `Role::Positive` |
| `negative` | A **Failed** result or a value with negative meaning. `palette.negative` · `Role::Negative` |
| `warning` | A retry warning or an incomplete result needing attention. `palette.warning` · `Role::Warning` |
| `busy` | The spinner beside **Loading** or **Saving**. `palette.busy` · `Role::Busy` |
| `focus` | The background behind the selected table row or select option. `palette.focus` · `Theme::cursor()` |
| `codeKey` | `name` in `{ name: 'Ada' }`. `palette.code_key` · `Role::CodeKey` |
| `codeString` | `'Ada'` in `{ name: 'Ada' }`. `palette.code_string` · `Role::CodeString` |
| `codeNumber` | `42` in `{ count: 42 }`. `palette.code_number` · `Role::CodeNumber` |
| `codeLiteral` | `true`, `false` or `null` in JSON5 content. `palette.code_literal` · `Role::CodeLiteral` |

The four code roles require the `json5` feature. Comments and punctuation use
`Muted`; they do not have separate palette colors. These roles style Myr's JSON5
viewer. Your editor's own colorscheme controls [Neovim highlighting](../../../../docs/neovim.md).

## Exact values

Named colors use the terminal’s ANSI palette. `default` uses the terminal’s
own foreground or background. Each column shows a built-in palette before
overrides. Custom themes inherit omitted colors from their `base`, which
defaults to `terminal`.

The tables abbreviate `catppuccin-mocha` to **Mocha** and `catppuccin-latte`
to **Latte**. Use the full names in settings.

<!-- Generated region and palettes.svg: crates/myr-layout/examples/palette_docs.rs. -->
<!-- BEGIN GENERATED PALETTE VALUES -->

| Key | terminal | lavender |
| --- | --- | --- |
| `text` | `default` | `#e6e0f0` |
| `background` | `default` | `#181622` |
| `muted` | `default` | `#c1b7d0` |
| `accent` | `magenta` | `#f080cb` |
| `accent2` | `blue` | `#b9a0f3` |
| `accent3` | `cyan` | `#7edbd0` |
| `accent4` | `yellow` | `#efc68d` |
| `positive` | `green` | `#7cdda4` |
| `negative` | `red` | `#ff8292` |
| `warning` | `yellow` | `#f2cd86` |
| `busy` | `blue` | `#b9a0f3` |
| `focus` | `#2b273f` | `#353047` |
| `codeKey` | `cyan` | `#a1dce6` |
| `codeString` | `green` | `#9bd8ad` |
| `codeNumber` | `yellow` | `#eac28a` |
| `codeLiteral` | `magenta` | `#d7a6ef` |

| Key | slate | paper |
| --- | --- | --- |
| `text` | `#e1e9f2` | `#292b38` |
| `background` | `#17212d` | `#f5f1e9` |
| `muted` | `#afbfce` | `#626273` |
| `accent` | `#75c8e7` | `#6e43a3` |
| `accent2` | `#8aaff1` | `#315ea8` |
| `accent3` | `#c8aceb` | `#146b65` |
| `accent4` | `#e9b38c` | `#94451e` |
| `positive` | `#8bd6ab` | `#226b42` |
| `negative` | `#f18c9c` | `#b22d49` |
| `warning` | `#edc78d` | `#895700` |
| `busy` | `#75c8e7` | `#6e43a3` |
| `focus` | `#2c4054` | `#ded7eb` |
| `codeKey` | `#75c8e7` | `#226375` |
| `codeString` | `#8bd6ab` | `#35632f` |
| `codeNumber` | `#edc78d` | `#85511f` |
| `codeLiteral` | `#c8aceb` | `#804c9f` |

| Key | Mocha | Latte |
| --- | --- | --- |
| `text` | `#cdd6f4` | `#4c4f69` |
| `background` | `#1e1e2e` | `#eff1f5` |
| `muted` | `#a6adc8` | `#5c5f77` |
| `accent` | `#cba6f7` | `#7e29ee` |
| `accent2` | `#89b4fa` | `#0a54e8` |
| `accent3` | `#94e2d5` | `#116c72` |
| `accent4` | `#fab387` | `#ab3f01` |
| `positive` | `#a6e3a1` | `#2d701e` |
| `negative` | `#f38ba8` | `#c30e35` |
| `warning` | `#f9e2af` | `#895712` |
| `busy` | `#b4befe` | `#7e29ee` |
| `focus` | `#313244` | `#dce0e8` |
| `codeKey` | `#89b4fa` | `#0a54e8` |
| `codeString` | `#a6e3a1` | `#2d701e` |
| `codeNumber` | `#fab387` | `#ab3f01` |
| `codeLiteral` | `#cba6f7` | `#7e29ee` |

| Key | dracula |
| --- | --- |
| `text` | `#f8f8f2` |
| `background` | `#282a36` |
| `muted` | `#f8f8f2` |
| `accent` | `#bd93f9` |
| `accent2` | `#8be9fd` |
| `accent3` | `#ff79c6` |
| `accent4` | `#ffb86c` |
| `positive` | `#50fa7b` |
| `negative` | `#ff5555` |
| `warning` | `#f1fa8c` |
| `busy` | `#8be9fd` |
| `focus` | `#353747` |
| `codeKey` | `#8be9fd` |
| `codeString` | `#f1fa8c` |
| `codeNumber` | `#ffb86c` |
| `codeLiteral` | `#bd93f9` |

<details>
<summary>Measured accent contrast</summary>

The Base column uses the normal background. Focus uses the selected row’s background. Terminal colors depend on the user’s palette.

| Theme | Key | Base | Focus |
| --- | --- | --- | --- |
| terminal | `accent` | Varies | Varies |
| terminal | `accent2` | Varies | Varies |
| terminal | `accent3` | Varies | Varies |
| terminal | `accent4` | Varies | Varies |
| lavender | `accent` | 7.36:1 | 5.20:1 |
| lavender | `accent2` | 7.98:1 | 5.64:1 |
| lavender | `accent3` | 10.99:1 | 7.77:1 |
| lavender | `accent4` | 11.16:1 | 7.89:1 |
| slate | `accent` | 8.65:1 | 5.68:1 |
| slate | `accent2` | 7.34:1 | 4.82:1 |
| slate | `accent3` | 8.17:1 | 5.36:1 |
| slate | `accent4` | 8.74:1 | 5.74:1 |
| paper | `accent` | 6.22:1 | 5.02:1 |
| paper | `accent2` | 5.65:1 | 4.56:1 |
| paper | `accent3` | 5.61:1 | 4.52:1 |
| paper | `accent4` | 5.96:1 | 4.80:1 |
| Mocha | `accent` | 8.07:1 | 6.19:1 |
| Mocha | `accent2` | 7.79:1 | 5.97:1 |
| Mocha | `accent3` | 11.01:1 | 8.44:1 |
| Mocha | `accent4` | 9.27:1 | 7.10:1 |
| Latte | `accent` | 5.40:1 | 4.62:1 |
| Latte | `accent2` | 5.39:1 | 4.61:1 |
| Latte | `accent3` | 5.44:1 | 4.65:1 |
| Latte | `accent4` | 5.39:1 | 4.61:1 |
| dracula | `accent` | 5.90:1 | 4.87:1 |
| dracula | `accent2` | 10.29:1 | 8.48:1 |
| dracula | `accent3` | 5.97:1 | 4.92:1 |
| dracula | `accent4` | 8.36:1 | 6.89:1 |

</details>

<!-- END GENERATED PALETTE VALUES -->

## Accepted color values

| Example | Accepted value |
| --- | --- |
| `'#e7a0d6'` | Six hexadecimal digits specifying red, green and blue |
| `'magenta'` | A named ANSI color |
| `'default'` | The terminal’s default foreground or background |
| `177` or `0xb1` | A color index from 0 to 255 |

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
  color setting. Myr retains bold/dim distinctions and its reverse-video cursor.
- **Gradients:** widgets can derive intermediate colors from any two palette entries.
  Two RGB endpoints interpolate smoothly; ANSI, indexed and default endpoints use
  the nearest endpoint. Gradients introduce no additional theme keys.

Use the [gradient recipe](../recipes/themes.md#use-gradients-in-custom-widgets) for
horizontal, vertical and value-based rendering. Select colors from the active view
on each draw so custom widgets follow live theme previews. Readable labels should
remain independent of a gradient; arbitrary color pairs do not guarantee contrast.
