# Choose or create a theme

[Documentation](../guide.md) / How-to / Themes

Set `theme` in your application's embedded `.myr` configuration or its user override:

```text
app { theme: 'lavender' }
```

Themes belong to Myr and can be reused across applications. Widgets choose colors
from the shared palette; a theme does not need application-specific keys.

Myr supplies seven palettes. They cover panes, focus, tables, forms, logs, charts,
loading indicators, and JSON5 highlighting through shared semantic colors.

| Theme | Appearance |
| --- | --- |
| `terminal` | Your terminal's foreground, background, and ANSI colors; Myr's original focus highlight. Default. |
| `lavender` | Dark plum background, pink, lavender, teal and gold accents |
| `slate` | Dark blue-gray background, cyan, blue, lavender and peach accents |
| `paper` | Warm light background, dark text, purple, blue, teal and rust accents |
| `catppuccin-mocha` | Dark Catppuccin pastels: mauve, blue, teal and peach |
| `catppuccin-latte` | Light Catppuccin, with darker foreground colors for contrast |
| `dracula` | Dark background; vivid purple, cyan, pink and orange |

See [palette swatches and contrast adaptations](../reference/palettes.md) to compare them.

<details>
<summary>Table of contents</summary>

- [Preview themes in the app](#preview-themes-in-the-app)
- [Customize a palette](#customize-a-palette)
- [Share a theme file](#share-a-theme-file)
- [Color reference](#color-reference)
- [Connect themes to your app](#connect-themes-to-your-app)
- [Use gradients in custom widgets](#use-gradients-in-custom-widgets)
- [Apply edits live](#apply-edits-live)

</details>

## Preview themes in the app

Run `:theme` to open Myr's theme pane. It floats by default; users can place it
in a screen grid or change its appearance through ordinary pane settings.
The bordered **Palette** group takes the right third of wide pickers and stacks
below the theme list in narrower ones. It follows the highlighted theme, showing
all 16 labeled swatches and their configuration values, including custom palettes.
If the colors need more space, use `PgUp` / `PgDn` or wheel over the palette to
scroll its colors; `j` / `k` still select themes. Monochrome retains the labels and values without colored swatches.

| Input | Result |
| --- | --- |
| `j` / `k`, arrows, or `Ctrl-j` / `Ctrl-k` | Focus a theme and preview it across the app |
| Click a row | Focus and preview that theme; keep the picker open |
| `/` | Filter built-in and configured custom names |
| `Enter` | Save the selected theme and close the picker |
| `Esc` | Close the picker and restore its opening theme |

While filtering, Enter accepts the filter and Esc cancels it; press again to
accept or close the picker. An unavailable custom file shows an error and keeps
the last valid preview. Fix the file and reopen the picker to try again.

With a user config path, Myr saves `app.theme` when you accept a choice,
so it is selected on the next launch. Previewing and cancelling never write to the
file. Other settings and comments are preserved. A save error stays in the picker
so you can retry or cancel. After a successful save the opening palette remains
active until the host publishes the complete configuration. Without a user config
path, accepting a theme updates the session immediately, including any pending
navigation change. Cancelling a later preview restores that accepted palette.

## Customize a palette

Give your theme a name and override only the colors you want to change:

```text
app {
  theme: 'dusk',
  themes: {
    dusk: {
      base: 'lavender',
      colors: {
        accent: '#e7a0d6',
        focus: '#40344f',
      },
    },
  },
}
```

`base` names a built-in palette; it defaults to `terminal`. Custom names are
case-sensitive and cannot replace a built-in name. User definitions merge with
embedded definitions, so a user can override one color in an app's inline theme.

The four general-purpose colors are `accent`, `accent2`, `accent3` and `accent4`.
Changing a background can lower their contrast. The picker and config diagnostics
warn about RGB accent pairs below 4.5:1 on `background` or `focus`, while still
allowing preview, selection and saving. See the [accent comparison](../reference/palettes.md#four-accents).

## Share a theme file

Put the palette in a JSON5 file, such as `~/.config/myr/themes/dusk.json5`:

```json5
{
  base: 'lavender',
  colors: {
    accent: '#e7a0d6',
    focus: '#40344f',
  },
}
```

Reference it from each app's user configuration:

```text
app {
  theme: 'dusk',
  themes: {
    dusk: { file: '~/.config/myr/themes/dusk.json5' },
  },
}
```

The path can be absolute, start with `~/`, or be relative to the configuration
file that declares it. Files are loaded by explicit reference; Myr does not scan
a global theme directory. A definition uses either `file` or `base`/`colors`.
To switch an inherited inline definition to a file, give the file-backed theme
a new name. Theme files cannot include other files or inherit custom themes.

Configuration resolution loads the selected palette. Contrast diagnostics also read
explicitly referenced theme files. Opening the picker loads all configured choices
once. Invalid colors, unknown keys, and missing selected files produce configuration diagnostics with source locations. An unavailable
unselected file stays in the picker as an error entry.

## Color reference

The [visual palette reference](../reference/palettes.md) shows every built-in theme,
all 16 colors, UI usage examples, exact values and accepted color formats.
Themes change colors; they do not change layouts or key bindings.

## Connect themes to your app

Use a `layout::ConfigSession` for the published configuration and user path.
Expose the current screen, terminal size, `PaneHost`, `Focus`, and shared
`InputDispatcher` through
`Application::configuration`, returning a `layout::ConfigView`. The terminal
runner then routes framework interactions automatically. In your normal pane renderer,
call `session.draw_pane(frame, id, settings, presentation)` first. A `true` result
means Myr drew that pane; otherwise draw your app's widget. This keeps framework
panes in the same drawing order as app panes and overlays. If an app-owned
modal overlay temporarily owns input outside `PaneHost`, return `None` from
`Application::configuration` while that overlay is open.

Use the same active input for dispatch and discovery. Set `ConfigView::input`
to the host dispatcher, including its global shortcuts. Pass your app's widget
selector to both methods on `session.input(...)`.

- `active(select_widget)` finds bindings for help and commands. When a
  framework pane has focus, Myr uses that pane's bindings.
- `event(event, now, select_widget)` routes input and command-pane actions
  through the same input configuration.

Handle the resolved app action directly in `Application::action(action, count)`.
Do not replay the key into another widget.

Include `session.actions(app_actions)` in the command/help catalog and forward
otherwise unhandled actions to `session.action(action)`. Picker navigation,
filtering, preview, cancellation and saving stay inside Myr. Pane mode uses the
host's navigation bindings. Unknown picker keys cannot reach an underlying app
widget. Temporarily visiting help preserves the picker query and selected theme.

Use `session.theme()` when drawing custom app chrome and
`session.input(...).context(select_widget)` for the active input mode in a status
bar. See [input composition](input-routing.md#include-framework-panes).

With `ConfigRuntime`, use [the ordinary reload path](configuration.md#coordinate-the-config-lifecycle).
If you manage `ConfigSession` directly, defer publication while `session.active()`.
At an idle boundary, take the candidate from `session.take_update()`, validate
concurrent settings across all visits and call `session.publish(candidate)` only
on success. Dropping a rejected candidate keeps the previous UI and palette.
The saved file still contains the edits.

Custom widgets receive the theme in `widget::View`. Use its semantic roles instead
of assigning colors directly:

```rust
use myr::{
    ratatui::{Frame, widgets::Paragraph},
    theme::Role,
    widget::View,
};

fn connection_status(frame: &mut Frame<'_>, view: View) {
    let status = view.theme.line("Connected", Role::Positive);
    frame.render_widget(Paragraph::new(status), view.area);
}
```

An app without configuration can use
`Theme::builtin(BuiltinTheme::Paper, color)` or construct a `Palette` and call
`Theme::from_palette`. If you own the terminal loop, call
`theme.background(frame, frame.area())` before drawing.

> [!NOTE]
> Pass `false` for `color` when `NO_COLOR` is present. Monochrome keeps the shared
> bold/dim hierarchy and reverse-video cursor, ignoring palette colors.
> Reusable files require Myr's `layout-config` feature; Rust palettes do not.

### Configure the pane

`themes` is included in application definitions automatically. The same settings
work globally and inside a screen's `panes` block:

```text
pane themes {
  title: 'Appearance',
  border: true,
  floating: { width: 104, height: 24 },
}
```

A grid can include `themes` like any other pane. Omitted themes remain reachable
with `:theme`. Myr uses the existing pane host, restores focus on close, and does
not add a screen-history entry. Framework panes use the host's ordinary pane renderer.

## Use gradients in custom widgets

Choose accents for your app's categories and series; no palette color is reserved
for charts. For example, `view.theme.span("Account", Role::Accent3)` gives an account
label an accent without assigning it a status meaning.

Choose two colors from the current theme when rendering:

```rust
use myr::{ratatui::style::Color, theme::Theme};

fn column_color(theme: Theme, column: usize, column_count: usize) -> Color {
    let palette = theme.palette();
    let gradient = theme.gradient(palette.accent2, palette.accent4);
    gradient.step(column, column_count)
}
```

`step(index, length)` includes both endpoints. The same method works for row
indices. Use `at(fraction)` for a normalized value such as CPU usage; values are
clamped to 0–1. A zero- or one-cell range uses the start color.

For an already rendered region, recolor its foregrounds across columns or rows:

```rust
use myr::{ratatui::{Frame, layout::Direction}, widget::View};

fn tint_plot(frame: &mut Frame<'_>, view: View) {
    let palette = view.theme.palette();
    let gradient = view.theme.gradient(palette.accent2, palette.accent4);
    gradient.foreground(frame.buffer_mut(), view.area, Direction::Vertical);
}
```

`background` does the same for cell backgrounds. Both helpers clip to the buffer
without changing symbols, modifiers or the other color. Apply them to the plot or
bar region; keep labels outside it when their contrast would vary along the ramp.

| Endpoints | Result |
| --- | --- |
| Two RGB colors | Smooth interpolation of encoded sRGB channels |
| ANSI, indexed or terminal-default color | Nearest endpoint; Myr does not assume the terminal's RGB palette |
| Color disabled | Terminal-default color throughout |

Derive the gradient from `view.theme` each draw to follow live previews. The app
chooses what a gradient represents; every Myr theme supplies the same palette keys.

## Apply edits live

`ConfigWatcher` watches the user configuration **and the selected theme file**.
Changing either produces a validated configuration through the same reload path.
Your app applies the new theme alongside its other settings; invalid edits leave
its last good configuration in place.

On a successful update:

1. Apply validated custom app settings at a safe boundary.
2. Call `session.publish(configuration)` and redraw.

Table columns can declare `.role(Role::Accent)` after their display formatter and
before `.sort_by(...)` or `.unsortable()`. Use `.role_by(|row| ...)` when the role
depends on a row's value, such as positive and negative amounts. For mixed roles
in one cell, use
`Column::cell` with `Cell::spans`. Myr resolves those colors when drawing; it does
not rerun formatters or sorting when the palette changes. Explicit Ratatui styles
stay literal. Use `text::SemanticLine` for retained text (also exported as `table::Cell`).
`TextView::semantic(&lines, &mut scroll)` resolves roles when drawn. Custom chrome
can pass `line.resolve(theme)` to a Ratatui paragraph. `SemanticLine::style` applies
explicit overrides after roles, such as removing bold without fixing a color.
`json5::semantic(source)` returns retained semantic lines without retokenizing on
theme changes. Literal Ratatui lines remain supported by `TextView::new` and
`json5::highlight(source, theme)`.

Alignment is independent of semantic colors and column width. For example, a
mixed-currency total can use the same right alignment as its body cells:

```rust
use myr::{ratatui::{layout::Alignment, text::Span}, table::{Cell, Column, Table}, theme::Role};

let amount = || Cell::spans([
    (Span::raw("+12 USD "), Role::Positive),
    (Span::raw("-3 CAD"), Role::Negative),
]);
let table = Table::new(
    vec![Column::cell("Amount", |_: &()| amount())
        .unsortable()
        .alignment(Alignment::Right)],
    vec![(1, ())],
    None,
)?.with_footer_cells(vec![vec![amount()]])?;
```

`with_footer_cells` replaces totals and requires one cell per column. Totals share
column sizing, alignment and visibility; they are excluded from selection and
yank. Use `with_footer_rows` for existing literal Ratatui lines.

Keep models, selection, filters, form drafts, and navigation history intact. The
[layout example](../../examples/layout/reload.rs) demonstrates this, including
retained screens. Rendering a theme never initiates data loading or navigation.

The [Myr LSP](../../../../docs/lsp.md) completes theme names and color-role keys in
`.myr` settings. With an application catalog, validation also checks the selected
file. Standalone theme files use ordinary JSON5 editor support.
