# Visual style

[Documentation](guide.md) / Reference / Visual style

<details>
<summary>Table of contents</summary>

- [See the reference UI](#see-the-reference-ui)
- [Semantic roles](#semantic-roles)
- [Focus and selection](#focus-and-selection)
- [Keybind hints](#keybind-hints)
- [Loading states](#loading-states)
- [Component layout](#component-layout)
  - [Tables and lists](#tables-and-lists)
  - [Forms and input](#forms-and-input)
  - [Theme picker](#theme-picker)
  - [Text, help, and diagnostics](#text-help-and-diagnostics)
- [JSON5 syntax highlighting](#json5-syntax-highlighting)
- [Optional Kitty graphics](#optional-kitty-graphics)
- [Review a visual change](#review-a-visual-change)

</details>

**One terminal surface, semantic colors, consistent focus.** Use `Theme` roles so
an app's components remain readable together. [Choose or create a theme](recipes/themes.md)
to change the palette without changing interaction rules.

[Roles](#semantic-roles) · [Focus](#focus-and-selection) · [Hints](#keybind-hints) ·
[Loading](#loading-states) · [Components](#component-layout)

## See the reference UI

![Actual playground output showing focused and unfocused panes, dim metadata, foreground key hints, and a chart.](../../../docs/assets/playground.png)

Panes and floating content share the active theme's background. Borders, titles,
and spacing separate them. The default `terminal` theme uses ANSI colors with a
`#2b273f` focus background; other themes supply their own colors.

## Semantic roles

See the [visual palette reference](reference/palettes.md) for swatches, exact values
and usage examples for all 16 colors in every built-in theme.

| Role | Style | Use |
| --- | --- | --- |
| `Text` | Theme foreground | Content and input values |
| `Muted` | Theme muted color plus dim | Supporting text, labels, metadata, rules |
| `Strong` | Bold foreground | Headings, important values, totals |
| `Keybind` | Bold foreground, clearing inherited color and dimming | Keys and exact-case mnemonics |
| `Accent` | Accent color | Focused pane borders and titles, prompt marker, scroll thumb |
| `Positive` | Positive color | Success states and positive values |
| `Negative` | Negative color | Errors and negative values |
| `Warning` | Warning color | Conditions that need attention |
| `Accent2` / `Accent3` / `Accent4` | Extra accent colors | App-defined categories, identities or chart series |
| `Busy` | Busy color | Loading or saving spinner |

Themes are shared across Myr applications. Custom widgets use the common palette;
themes do not require names for a particular app's widgets. Gradients can derive
visual variation from two palette colors across rows, columns or a value range.
Keep numeric labels readable independently of the gradient. See
[gradient rendering](recipes/themes.md#use-gradients-in-custom-widgets).

“Foreground” comes from the theme; `terminal` inherits it from the terminal. Use
`Theme::cursor`, `on_cursor`, and `marked` for state instead of assigning colors
in individual views.

## Focus and selection

**Rows, select options, and buttons use the same focus treatment.**

| State | Treatment |
| --- | --- |
| Focused item | Focus background, bold primary text, dim secondary text |
| Marked table row | Accent foreground across all cells and a full-row focus background |
| Focused pane | Accent border/title; foreground mnemonic |
| Unfocused pane | Dim border/title |
| Monochrome focus | Reverse video with terminal foreground/background; muted text stays dim |

For a bordered table, `Table::render` returns cursor-row bounds. Pass them with
the outer pane rectangle to `pane::row_marker`:

```text
border cell   inner padding   content
     ▐        focus bg        selected row
     └──────── no gap ────────┘
```

The right-half block occupies the border cell; its outer half keeps the terminal
background. Fill existing padding with the focus background. The cursor border
marker reserves no table space. Redraw the pane to restore its border when the row
moves. Borderless tables can omit this decoration.

Marked rows and visual ranges use accent text over the focus background, including
account/status colors supplied by the host. The same treatment remains when pane
focus moves away. Monochrome uses reverse video, so selection remains visible
when `NO_COLOR` suppresses color commands. Selection adds no font emphasis,
icons or gutter; headers, rows and totals keep their alignment. The
existing cursor border marker still identifies the focused row.

## Keybind hints

`Keybind` is distinct from `Strong` and `Accent`, even though it currently shares
bold foreground with `Strong`. Keep it consistent everywhere.

| Place | Hint | Surrounding text |
| --- | --- | --- |
| Pane title | Exact bound character | Focused accent / unfocused dim |
| Controls | `/`, `s`, other keys | Dim labels; values use their content role |
| Help | Key column | Bold scope, dim task group, normal description |
| Button | Exact character in `[ save ]` | Normal label or shared focus treatment |
| Navigation | Bound key | Exact active destination accent; others dim |

> [!IMPORTANT]
> A hint must remain foreground and undimmed, even inside an accent or dim title.
> The active `:` / `/` **prompt marker** uses Accent; a hint explaining that key does not.

Do not underline or change mnemonic case. A displayed `T` means uppercase T.
`Pane::with_title` recomputes the mnemonic in a renamed title; hosts requiring it
must reject a title without that exact character. Myr preserves the host's
supplied case.

Use `theme.span(keys, Role::Keybind)` with separate label/value spans, or
`theme.hint_line` for a conventional shortcut row. Do not parse arbitrary prose
to guess which characters are keys. The active keymap decides availability.

The playground puts hints in useful existing UI and `?` help, without a permanent
shortcut footer. Hosts can still compose their own headers and footers.

## Loading states

| State | Right side of title | Content |
| --- | --- | --- |
| Pending | Busy-colored braille spinner + normal Loading/Refreshing + dim elapsed time | Keep prior data |
| Failed | Negative-colored `! Failed`, no elapsed time | Error plus prior data, if any |
| Success / idle / cancelled | No status | Current content |

`Pane::title_right` clips content while leaving room for the left title.
`LoadingIndicator` advances at 110 ms when the host redraws; it owns no timer.
`LoadStatus` includes the failed state. Both reset inherited title styling, so a
focused pane never gives the loading label its accent color.

A persistent last-load time belongs in host-chosen controls or footer content.
There is no automatic Loaded badge. For a clickable right-title control,
`title_right_area` returns the same clipped region used when drawing.

## Component layout

### Tables and lists

- Dim headers/rules; normal content; numeric columns right-aligned.
- Shared two-space column gaps, including headerless command and choice lists.
- Sort controls show the declared default immediately, then the user's override.
  Omit the control when there are no sortable columns.
- Totals align to body columns below one rule and remain outside scrolling.
  Use `with_footer_rows` for stacked totals such as separate currencies.

### Forms and input

Fields use ordinary pane borders and horizontal padding. Labels name the field;
values belong in the field. Empty placeholders are dim and never become data.
Select options and buttons reuse the focused-row style.

`Footer` stays at the bottom of content, above a reserved input row. Register the
pane's content bounds first, then render the body inside the rectangle the footer
returns. Wrapped footer lines retain styling.

Bottom-border input preserves both corners and unused border. Reserved rows remain
empty when inactive. Overlays clear only their own surface. See [input placement](reference/interaction.md#place-input-where-it-belongs).

### Theme picker

The theme list and a labeled palette preview share one pane. Swatches show raw
palette colors without emphasis modifiers; labels retain the active text style.
The preview sits in a bordered group with one cell of inner padding. At 96 or more
content columns, the list takes two-thirds of the width and the palette takes the
right third. Below that width, the palette stacks beneath the list. Its swatches
use two columns when the group is wide enough and scroll independently when needed.
This group is widget content, with no separate pane identity or focus target.
Changing themes resets its scroll; filtering and theme selection keep their usual
keyboard behavior. Monochrome shows color values without colored swatches.

### Text, help, and diagnostics

Use wrapped scrolling rather than inaccessible clipped text. Reserve a separate
right-edge gutter for the dim track/accent thumb; hide it when content fits.
Help aligns task/key/description columns. History aligns title/context/current
status, omitting empty context and hiding it at narrow widths.

Logs use bold timestamp/operation, negative-colored errors, normal trace/details, and dim source
context. They use the same filter controls and scroll marker as other views.
The [utility pane reference](reference/utility-panes.md) covers fixed/floating composition.

## JSON5 syntax highlighting

Enable `json5`, then use `json5::highlight(source, theme)` for ordinary Ratatui lines.
It is a tolerant lexer, not validation or formatting; cache lines until source or
theme changes. Source spelling, whitespace, and incomplete drafts remain intact.

| Role | Theme key | No color |
| --- | --- | --- |
| `CodeKey` | `codeKey` | Bold |
| `CodeString` | `codeString` | Normal |
| `CodeNumber` | `codeNumber` | Normal |
| `CodeLiteral` | `codeLiteral` | Bold |

Comments and punctuation use the `Muted` role and appear dim in monochrome.

For **editor** highlighting of whole `.myr` files, use [Neovim support](../../../docs/neovim.md).

## Optional Kitty graphics

Enable the `kitty` Cargo feature on `myr` to add images to a text interface.
For apps using `layout-config`, choose the startup preference in the
[app block](layout.md#application-settings).

```text
app { graphics: 'kitty' }
```

| Preference | When Kitty is available | Otherwise |
| --- | --- | --- |
| Omitted | Text | Text |
| `'text'` | Text with a session switch | Text |
| `'kitty'` | Images with a session switch | Text |

A user's `app { graphics: 'text' }` overrides an app that prefers images.
The configuration remains valid in builds without the `kitty` feature.
Myr recognizes Rex and Kitty through terminal environment hints without
reading keyboard input. Set `MYR_KITTY=1` to declare another terminal compatible
with the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/).
`MYR_KITTY=0`, `NO_COLOR`, dumb terminals, tmux and GNU Screen keep the text view.

### Switch a running app

On a compatible terminal, an explicit preference adds `:graphics` to
`ConfigSession::actions`. Use it to switch all panes together, or run
`:graphics text` or `:graphics kitty` to choose a view. These commands leave
the settings file alone. An unrelated reload preserves the current view.
Changing the configured preference applies it at the next publication.

[Configured input](recipes/input-routing.md) handles the command through
`complete_utility`. Myr assigns no key. Apps can bind `Action::Custom("graphics")`
in the contexts they choose and route it to `ConfigSession::action`.

### Draw a widget in either mode

Render text and hit targets as usual, then render `&kitty::Image` over the
same rectangle. The configured runner suppresses images in text mode. To skip
expensive image generation, check `session.graphics() == kitty::Mode::Graphics`
first. A [standalone program](../examples/kitty.rs) can select its mode with
`kitty::Mode::detect().with_preference(layout::GraphicsPreference::Kitty)`
and draw images only in graphics mode.

`Image::rgb` takes a width and height in pixels and one row-major RGB byte
triplet per pixel. Placements use terminal cells. Matching images share an
upload. The runner removes unused placements on the next frame and releases
images before handing off the terminal. Plain Ratatui backends and copy still
see the text. Use separate images for regions that should remain visible
independently beneath a dialog.

## Review a visual change

- [ ] Inspect normal, focused, marked, and focused-plus-marked states.
- [ ] Check hints inside focused/dim titles, controls, help, and buttons.
- [ ] Check padding, totals, input corners, and scroll gutters.
- [ ] Inspect real captures at 80 and 120 columns, including monochrome.
- [ ] Run the focused component/workflow checks and update this reference.

Monochrome still uses bold/dim hierarchy. A passing text assertion does not verify
contrast or alignment. See [capture tooling](../../../docs/assets/README.md) and
[focused validation](../../../docs/testing.md).

Implementation: [theme](../src/theme.rs), [panes](../src/pane.rs),
[tables](../src/table.rs), [loading](../src/loading.rs), [input areas](../src/input_area.rs).
