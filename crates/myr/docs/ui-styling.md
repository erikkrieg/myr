# Visual style

[Documentation](guide.md) / Reference / Visual style

<details>
<summary>Table of contents</summary>

- [See the reference UI](#see-the-reference-ui)
- [Interface styles](#interface-styles)
- [Semantic roles](#semantic-roles)
- [Focus and selection](#focus-and-selection)
- [Keybind hints](#keybind-hints)
- [Loading states](#loading-states)
- [Component layout](#component-layout)
  - [Tables and lists](#tables-and-lists)
  - [Forms and input](#forms-and-input)
  - [Theme picker](#theme-picker)
  - [Text, help, and diagnostics](#text-help-and-diagnostics)
- [Draw in terminal cells](#draw-in-terminal-cells)
  - [Show labeled values](#show-labeled-values)
  - [Use a Ratatui widget directly](#use-a-ratatui-widget-directly)
- [JSON5 syntax highlighting](#json5-syntax-highlighting)
- [Optional Kitty graphics](#optional-kitty-graphics)
  - [Choose a background](#choose-a-background)
  - [Switch a running app](#switch-a-running-app)
  - [Draw a widget in either mode](#draw-a-widget-in-either-mode)
  - [Draw or animate an image](#draw-or-animate-an-image)
- [Review a visual change](#review-a-visual-change)

</details>

Use `Theme` roles for colors that follow the user's palette. See
[Choose or create a theme](recipes/themes.md) for live previews and custom palettes.

## See the reference UI

![Actual playground output showing focused and unfocused panes, dim metadata, foreground key hints, and a chart.](../../../docs/assets/playground.png)

Panes and floating content share the active theme's background. Borders, titles,
and spacing separate them. The default `terminal` theme uses ANSI colors with a
`#2b273f` focus background; other themes supply their own colors.

## Interface styles

In a configured app, run `:style` and move with `j` and `k` to preview how the
same layout looks with different pane frames, headers, footers and controls.
Press `Enter` to keep the preview for this session or `Esc` to go back.
Use `:theme` to change the colors independently.

| Style | What changes |
| --- | --- |
| `classic` (default) | Thin borders and inline labels |
| `ribbon` | Solid title tabs, tinted panes and a segmented status bar |
| `folio` | Numbered headings and rounded frames |
| `commander` | Double frames, column dividers and reversed key labels |
| `desktop` | Striped window titles, shadows and textured gutters |
| `tiles` | Borderless panes separated by darker gutters |

Try `:style tiles` directly. To start every app this way, put
`app { style: 'tiles' }` in [shared preferences](layout.md#shared-preferences).
An app's `ui.myr` can override the choice or
[set a background](#choose-a-background).

Myr provides the picker and styling automatically. Both `draw_screen` and
`prepare_screen` paint the header and footer backgrounds. For custom content,
use `Theme::app_heading` to arrange a title and status or `Theme::pane_style`
to match a chart's background to its pane.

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

Rows and select options share a focus treatment.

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
| Button | Exact hotkey in the label or a separate shortcut | Accent fill on focus, reverse video in monochrome |
| Navigation | Bound key | Exact active destination accent; others dim |

> [!IMPORTANT]
> A hint must remain foreground and undimmed, even inside an accent or dim title.
> The active `:` / `/` **prompt marker** uses Accent; a hint explaining that key does not.

Do not underline or change mnemonic case. A displayed `T` means uppercase T.
`Pane::with_title` recomputes the mnemonic in a renamed title; hosts requiring it
must reject a title without that exact character. Myr preserves the host's
supplied case.

For actions, use [`ActionCatalog::hint_line` or `hint_groups`](reference/interaction.md#shortcut-hints)
so the active keymap decides which keys to show. For literal key labels,
use `theme.hint_line` or `theme.span(keys, Role::Keybind)` with separate
label and value spans. Do not infer keys from prose.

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

Fields keep their background as focus moves. The focused border shows
`i to type` or `i to choose` when space allows. Editing thickens the sides and
shows **INSERT** in the positive color or **SELECT** in the second accent.
The field label gains `*` when the draft changes. Placeholders stay dim.
Focused [adjustable fields](reference/interaction.md#adjust-values-in-place)
show clickable chevrons when they fit alongside the whole value. Underlined
text in Insert mode signals that the next typed or pasted value replaces it.

Buttons keep their text labels and hit areas in both render modes. With Kitty
and an RGB palette, Myr draws rounded edges and icons around the text.

In [short forms](reference/interaction.md#forms) the submit button shrinks to
one row before fields scroll. A two-row field shows the label above the value
without a border. A single remaining row shows the focused value or button.
Paired submit and cancel buttons share one row. When space is tight, the
focused button takes priority.
Scrollbars hide when fewer than two columns would remain for content.

`Footer` stays at the bottom of content, above a reserved input row. Register the
pane's content bounds first, then render the body inside the rectangle the footer
returns. Wrapped footer lines retain styling.

Help, history, logs and choice lists render their own `/` hint. The editor replaces
it on the bottom edge by default. [Tables](reference/tables.md) put filter and
sort hints there too, except in Classic. In Classic, use
`.with_controls_on_bottom_border()` to move them below the rows.
You can [override input placement](reference/interaction.md#place-input-where-it-belongs)
for an individual pane.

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

During [text search](reference/interaction.md#search-a-text-view), `TextView`
uses reverse video and bold for the current match and underlines other
matches. Both cues work in monochrome. The `/` and `?` prompts share the
bottom edge with pane filters. The match count stays beside the query
after Enter. Borderless panes reserve the last content row. Desktop keeps
the prompt above the window shadow.

Logs use bold timestamp/operation, negative-colored errors, normal trace/details, and dim source
context. They use the same filter controls and scroll marker as other views.
The [utility pane reference](reference/utility-panes.md) covers fixed/floating composition.

## Draw in terminal cells

Use `myr::render` in a `Program::draw` or `Widget::render` implementation.
`Frame` is the drawing target. A `Rect` uses columns and rows relative to
the terminal. Within a pane, draw inside `view.area` so that the border
and footer stay visible.

| When you want to… | Start with |
| --- | --- |
| Style a word or row | `Theme::span` or `Theme::line` with a [role](#semantic-roles) |
| Wrap a paragraph | `render::Paragraph` and `render::Wrap` |
| Arrange content within a widget | `render::Layout` and `render::Constraint` |
| Draw a chart | `myr::chart` for bars, line charts and sparklines |
| Paint individual cells | Implement `render::Drawable` against a `render::Buffer` |
| Preview a frame in memory | `render::Surface` |

Use [pane layouts](layout.md) for the screen itself. A `Drawable`
paints one frame. Keep input and configuration in the surrounding
[widget](concepts/widgets-and-panes.md).

### Show labeled values

A `Readout` draws a title, an optional hint and a right-aligned column of
values. Use the same readings in a single row when space is tight.
`draw_inline` returns the space still available for the heading. It drops
the hint first, then leaves out any label and value that cannot fit together.

```rust
use myr::{
    render::{Frame, Readout, Rect, Surface},
    theme::{Role, Theme},
};

fn draw(frame: &mut Frame, area: Rect, theme: Theme) {
    let queue = Readout::new("Queue")
        .row("ready", "12", Role::Positive)
        .row("waiting", "4", Role::Text)
        .hint("p", "pause");
    if area.height >= queue.height() {
        queue.draw(frame, area, theme);
    } else {
        let left = queue.draw_inline(frame, area, 24, theme);
        frame.render_widget(theme.line("Import", Role::Strong), left);
    }
}

let mut preview = Surface::new(36, 1);
preview.draw(|frame| draw(frame, frame.area(), Theme::new(true)));
assert!(preview.text().starts_with("Import"));
assert!(preview.text().contains("Queue · ready 12"));
```

In a real pane pass `view.area` and `view.theme`. To try both layouts
in the preview, call `preview.resize(36, 4)` before the next draw.

### Use a Ratatui widget directly

If you already have a Ratatui widget, pass it to the same frame.
`myr::ratatui` exposes the compatible library version. You can also
import widgets from your own dependency when the versions resolve
to the same widget and frame types.

```rust
use myr::{ratatui::widgets::Gauge, render::Surface};

let mut preview = Surface::new(20, 1);
preview.draw(|frame| {
    frame.render_widget(Gauge::default().percent(75), frame.area());
});
assert!(preview.text().contains("75%"));
```

## JSON5 syntax highlighting

Enable `json5`, then use `json5::highlight(source, theme)` for styled lines.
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

Pair a text drawable with an optional image using `myr::graphics::Graphic`.
The same code works in a text-only build. Enable the `kitty` feature on
`myr` to display images in a supported terminal. A standalone
[`Program`](../examples/kitty.rs) can then display them automatically.
To offer this as a build option, forward the feature in your own `Cargo.toml`.

```toml
[features]
kitty = ["myr/kitty"]
```

Run `cargo run` for text or `cargo run --features kitty` for automatic
detection. `myr::graphics::Mode::detect()` reports the standalone choice.
In a text-only build it always returns `Mode::Unavailable`.

Apps using `ConfigSession` opt in through the [app block](layout.md#application-settings).

```text
app { graphics: 'kitty' }
```

| Preference | When Kitty is available | Otherwise |
| --- | --- | --- |
| Omitted | Text unless a background image is set | Text |
| `'text'` | Text with a session switch | Text |
| `'kitty'` | Images with a session switch | Text |

A user's `app { graphics: 'text' }` overrides an app that prefers images.
The configuration remains valid in builds without the `kitty` feature.
Myr recognizes Rex and Kitty through terminal environment hints without
reading keyboard input. Set `MYR_KITTY=1` to declare another terminal compatible
with the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/).
`MYR_KITTY=0`, `NO_COLOR`, dumb terminals, tmux and GNU Screen keep the text view.

### Choose a background

Set the frame style and background in [shared preferences](layout.md#shared-preferences)
or one app's `ui.myr`. For borderless panes with darker gutters, use
`app { style: 'tiles' }`. Tiles shades the current palette's background.
If the terminal supplies that color, Myr uses the palette's focus color for the gutters.

For a gradient that follows the theme, add `background: 'gradient'`.

```text
app { style: 'tiles', background: 'gradient' }
```

To use a picture with any style, set `backgroundImage`. Relative paths start
at the file containing the setting.

```text
app { style: 'tiles', backgroundImage: '~/Pictures/sky.png' }
```

Myr includes no background image. Kitty displays a centered crop behind the
panes in any style. Supply a local PNG up to 16 MiB, 24 megapixels and 16,384
pixels per side. Text mode uses the style's usual background. If the app starts
in text mode on a compatible terminal, run `:graphics kitty` to show the image.

Use `:style` or `:background` to preview alternatives for the session.
Press `Enter` to accept or `Esc` to cancel. Switching palettes with `:theme`
keeps both choices.

### Switch a running app

On a compatible terminal, a graphics preference or background image adds `:graphics` to
`ConfigSession::actions`. Use it to switch all panes together, or run
`:graphics text` or `:graphics kitty` to choose a view. These commands leave
the settings file alone. An unrelated reload preserves the current view.
Changing the configured preference switches all panes on the next successful reload.

[Configured apps](recipes/input-routing.md#route-a-configured-screen) handle
the command automatically. To add a shortcut, bind `Action::Custom("graphics")`.
If you route actions yourself, pass it to `ConfigSession::action`.

For an app-specific control, read `session.graphics()` and call
`session.set_graphics(preference)`. Both work in every `layout-config`
build. Use `is_available()` to decide whether to offer the control and
`is_enabled()` to choose a layout. A widget with the same layout in
both modes can simply use `Graphic` and skip these checks.

### Draw a widget in either mode

Draw the fallback in the same cells as the image. The image closure can
return an `Image` or an `Option<Image>`. Myr only calls it on a graphics frame
when the target fits in the terminal. Return `None` to leave the text visible.

```rust
use myr::{
    graphics::{Graphic, Image},
    render::{Frame, Rect, Paragraph},
    theme::{Role, Theme},
};

fn warning(frame: &mut Frame, area: Rect, theme: Theme) {
    let label = Paragraph::new(theme.line("Warning", Role::Warning));
    let badge = Graphic::new(label).image(|| {
        let palette = theme.palette();
        let ink = palette.warning.rgb_or([255, 192, 64]);
        let paper = palette.background.rgb_or([20, 20, 24]);
        Image::from_fn(16, 16, |x, y| {
            if (7..=8).contains(&x) && matches!(y, 2..=9 | 12..=13) {
                ink
            } else {
                paper
            }
        })
    });
    frame.render_widget(badge, area);
}
```

`Image::from_fn` visits each pixel in row order from the top left. Both
coordinates start at zero. `ThemeColor::rgb()` returns the explicit RGB
channels when known. `rgb_or` accepts a fallback for terminal-owned colors.

For photos, use `Image::rgb(width, height, pixels)` with tightly packed
RGB8 bytes. Myr preserves those colors. Decode outside the draw loop and
pass a cached preview to `.image(|| preview.clone())`. Image clones share
pixels. When the preview is absent, the fallback can show the filename.

The fallback also supplies the text for copying and text-only terminals.
Myr scales each image to its cell rectangle. Opening a floating pane or
calling `pane::clear_overlay` clips underlying images to the visible regions
around the overlay. Each region keeps the corresponding part of the picture.
An optional [floating pane tint](layout.md#tint-the-screen-behind-a-pane)
affects visible image content and leaves the original image intact.
`Canvas::into_image` preserves pixels that match the canvas's initial background
color during tinting. Myr treats every pixel in a plain RGB photo as content.
If a later widget directly changes a cell or draws an image over it, the
affected region falls back to text. Use separate tiles for independent updates.
Equal images share an upload. The runner removes unused placements and releases
its images before handing off the terminal.

### Draw or animate an image

Choose the drawing features independently of the terminal backend.
All three paths produce the same `Image` for `Graphic::image`.

| Source | Myr feature | How to supply pixels |
| --- | --- | --- |
| Your own renderer or image decoder | None | Pass RGB8 bytes to `Image::rgb` or generate them with `Image::from_fn`. |
| Lines and rectangles | `draw-2d` | Draw into a `Canvas`, then call `into_image()`. |
| Solid geometry | `draw-3d` (includes `draw-2d`) | Give a `Canvas` and orthographic `Camera` to `Scene::new`. Draw depth-tested triangles, quads or boxes. |

Use `Camera::project` to locate a point on screen. Call `Scene::into_canvas`
to add a 2D overlay that stays in front of the scene. For a local update,
`Scene::region` draws to a smaller canvas using the same camera and a
pixel origin in the full image. Keep patch edges on terminal cell boundaries
when placing the resulting images. `Image::pixels()` and `Canvas::pixels()`
both borrow the colors as a row-major slice of `Rgb`. Use `Canvas::pixels_mut()`
for in-place effects.

Schedule a redraw when the next frame is due. Return `None` for the
deadline while idle. To pause in a hidden tab, request
[terminal focus reports](reference/interaction.md#terminal-input).

| Task | `ConfiguredApplication` | `Application` |
| --- | --- | --- |
| Set the next deadline | `wake_at` | `next_tick` |
| Advance and request a redraw | `on_tick` | `tick` |
| Allow one frame in flight | `use_background_output` | `background_output` |
| Read `FrameStats` after a flush | `on_frame` | `frame_presented` |

[Measure draw and output time](recipes/performance.md) before optimizing.
Background output lets the runner handle input during encoding and output.
The runner reads that choice once at startup. Keep expensive scene generation
out of the draw loop and retain the submitted state if you need to match a
flush to its frame.

`kitty-zlib` includes `kitty` and tries lossless compression from 32 KiB.
From 512 KiB it first samples the image and may skip noisy images.
Myr sends the compressed payload only if it saves bytes.

## Review a visual change

- [ ] Inspect normal, focused, marked, and focused-plus-marked states.
- [ ] Check hints inside focused/dim titles, controls, help, and buttons.
- [ ] Check padding, totals, input corners, and scroll gutters.
- [ ] Inspect real captures at 80 and 120 columns, including monochrome.
- [ ] Try the text fallback with `MYR_KITTY=0` and monochrome with `NO_COLOR=1`.
- [ ] Resize while a floating pane covers an image. Check that the area is
  restored when the pane closes.
