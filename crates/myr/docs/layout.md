# The `.myr` language

[Documentation](guide.md) / Configuration

<details>
<summary>Table of contents</summary>

- [Read your first layout](#read-your-first-layout)
- [Embedded screens and overrides](#embedded-screens-and-overrides)
- [Application settings](#application-settings)
- [Grids](#grids)
  - [Adapt to terminal size](#adapt-to-terminal-size)
- [Optional floating panes](#optional-floating-panes)
- [Settings](#settings)
- [Override priority](#override-priority)
  - [Layout inheritance is all-or-nothing](#layout-inheritance-is-all-or-nothing)
- [Table settings, when the app exposes them](#table-settings-when-the-app-exposes-them)
- [Errors and limits](#errors-and-limits)

</details>

**Name the panes, arrange them, then customize the settings the app exposes.**
A `.myr` file combines JSON5 settings with a small grid language.

[Grids](#grids) · [Settings](#settings) · [Override priority](#override-priority) ·
[Integration](recipes/configuration.md) · [Scoped editing](recipes/editing-config.md)

## Read your first layout

```text
pane documents { title: 'documents' }
pane preview   { title: 'preview', wrap: true }

screen home { title: 'Home' } [
  documents preview
  documents notes
]
```

*These names must be registered by the host; `wrap` is a widget-defined setting.*

```text
The grid                         The arrangement

  documents  preview             ┌─────────────┬─────────────┐
  documents  notes               │             │   preview   │
                                 │  documents  ├─────────────┤
                                 │             │    notes    │
                                 └─────────────┴─────────────┘
```

The repeated `documents` cells form one tall pane. You are arranging existing
widgets; the file does not define their Rust behavior or load their data.

## Embedded screens and overrides

An embedded definition supplies a grid for every screen. With a registered
`profile` pane, this is a complete **`app.myr`** for a single screen.

```text
screen home { backToParent: false } [profile]
```

A **user override** in a separate `ui.myr` can change just the settings.

```text
app { navigationKeys: 'escapeEnter' }
screen home { backToParent: true }
```

The app builds the definition with `layout::parse("app.myr", text)?.application(&catalog)?`,
then resolves the second file with `definition.resolve(&user.overrides)?`.
Here `home` keeps its `[profile]` grid. Screen-level
Escape can now request a parent if the host uses
[configured navigation](recipes/input-routing.md#configure-navigation).
The host supplies the parent route.

Parsing alone accepts a gridless declaration. Using it as an embedded screen
fails with `Application screens require a layout`. A user adding a **new**
screen must also supply a grid. See [layout inheritance](#layout-inheritance-is-all-or-nothing)
for what happens when an override supplies a replacement grid.

## Application settings

Use one unnamed `app` block per file:

```text
app {
  startScreen: 'home',
  theme: 'lavender',
  floatingOverlay: false,
  navigationKeys: 'shiftHjkl',
  banner: 'My workspace',
}
```

| Myr key | Meaning |
| --- | --- |
| `startScreen` | Exact screen name, or `null` to use the host's startup choice |
| `theme` | Built-in or custom theme name (default `terminal`) |
| `themes` | [Named palettes](recipes/themes.md) defined inline or by reference to reusable JSON5 files |
| `floatingOverlay` | Boolean (default `false`) that dims content behind the active floating pane when `true` |
| `graphics` | Prefer `text` (default) or [Kitty images](ui-styling.md#optional-kitty-graphics) with automatic text fallback |
| `navigationKeys` | [Navigation controls](reference/interaction.md#choose-navigation-keys) set to `shiftHjkl` (default), `hl` or `escapeEnter` |

The app owns all other keys, including `banner` in this example. Their values
can be any JSON5 that the app's settings contract accepts. Application settings
do not become pane or widget defaults.

**Priority:** Rust contract defaults → embedded `app` block → user `app` block.
Objects merge recursively; arrays and scalars replace. Omission inherits. A missing
`startScreen` defaults to `null`; an explicit `null` clears an inherited screen
choice. Names are checked against the complete resolved screen catalog, including
user-defined screens. Unknown names reject the configuration.

| When a setting changes | Effect |
| --- | --- |
| `startScreen` | Used when the host creates its first visit; reload never navigates |
| `theme` or selected theme file | The host applies the new palette and refreshes cached styling |
| `floatingOverlay` | Applies at the host's safe reload boundary |
| `graphics` | A new preference applies across panes at publication. `:graphics` switches views for this session only. |
| `navigationKeys` | Switches at an idle interaction boundary, retaining widget state |
| Custom app setting | The host decides whether to apply it live or on the next launch |
| Invalid app or widget setting | Reject the whole candidate; retain the last good configuration |

With `floatingOverlay: true`, the configured runner dims everything outside the
active floating pane. The pane keeps its normal colors and contrast. This applies
to app panes and framework panes such as help, commands, and themes; placing the
same pane in the screen grid does not dim its neighbors. Closing the float
restores the background. User `app { floatingOverlay: false }` disables the effect.
Table sort pickers use the same backdrop. They are centered on the screen and
drawn above other panes, even when the table occupies only part of the screen.
Reloads follow the app's normal safe boundary; an active theme preview defers
configuration changes until the picker closes.
RGB themes blend background content toward the theme's surface color; ANSI and
monochrome content uses the terminal's dim attribute.

Yank always highlights the visible copied text for 120 ms, then restores it.
Tables highlight only copied cells, excluding headers, controls, and borders.
Offscreen copied rows do not highlight unrelated visible rows. The runner draws
this feedback once and clears it at expiry without continuous animation frames.

Use [`:editAppConfig`](recipes/editing-config.md) to edit only application settings.
[`SettingsContract`](recipes/configuration.md#expose-application-settings) connects
these values to Rust types without giving configuration ownership of app data.

## Grids

A newline starts a row; whitespace separates cells. Names are case-sensitive and
can be quoted. Each repeated pane must fill a rectangle. `empty` reserves space
without becoming a focus target; its cells need not form a rectangle.

| Valid | Invalid |
| --- | --- |
| A name occupying one cell or a filled rectangle | An L-shaped or disconnected pane |
| At least one real pane | A grid containing only `empty` |
| Names registered in the pane catalog | An unknown pane implementation |

```text
screen home [
  documents documents preview
]
```

This is **one row and three equal columns**. `documents` spans two columns;
`preview` takes the third. Add newlines for more rows:

```text
screen home [
  documents documents preview
  documents documents summary
]
```

Rows also share space equally. The document pane spans both rows, while preview
and summary each take half the height. Boundaries round down to terminal cells;
neighboring panes meet without a configurable gap.

The Rust API uses the same cells:

```rust
use myr::layout::{GridSpec, LayoutSpec};

let layout = LayoutSpec::new(GridSpec::rows(&[
    &["documents", "documents", "preview"],
    &["documents", "documents", "summary"],
]));
```

Grid geometry consists only of cells and rectangular spans. Use terminal-size
variants to change the arrangement. Fixed/flexible track settings, gap options,
and nested group declarations are not supported in Rust or `.myr`.
If a pane cannot meet its declared minimum, arrangement returns
`ArrangeError::Pane`; define a smaller variant for that terminal size.

### Adapt to terminal size

```text
screen home [
  documents preview
] cols < 80 [
  documents
  preview
]
```

The first matching conditional variant wins; otherwise use the default grid.
Conditions inspect terminal `cols` and `rows`, even when content has a smaller area.
Use comparisons, parentheses, `&&`, and `||`; `&&` binds more tightly than `||`.

A variant can omit panes. Hosts can offer `:panes` to open an omitted pane temporarily
without losing its state. See [temporary pane access](recipes/omitted-panes.md).

> [!NOTE]
> Grid brackets are **not JSON arrays**. Use spaces and newlines between pane names,
> not commas. The `{ ... }` settings blocks are JSON5.

## Optional floating panes

Use the screen's `floating` list to make a catalog pane available without a grid
slot. The same pane can be fixed on another screen:

```text
screen overview [documents notes]
screen focused { floating: ['notes'] } [documents]
```

| Screen `floating` value | Effect |
| --- | --- |
| Omitted | Inherit the application's list; otherwise empty |
| `['notes', 'help']` | Replace the list with these optional panes |
| `[]` | Clear the inherited list |

Names must exist in the pane catalog and be unique. A listed pane cannot also
appear in that screen's default grid or any responsive variant. The screen still
requires a nonempty fixed grid. Grid replacement does not clear `floating`; clear
or replace the list explicitly when moving one of its panes into the grid.

These panes **start closed**. With [pane access](recipes/omitted-panes.md) installed,
`:panes` or an app action opens the retained widget. `PaneHost` presents one such
float at a time; opening another switches it without discarding either widget.
It creates no screen history and performs no loads, saves, or domain actions.

The pane's existing `floating: {position, width, height}` setting controls its
rectangle. This is separate from the screen's `floating: ['name']` membership.
An open float survives resize and valid reload until dismissed, even if its pane
moves into the grid or is removed from screen membership. Setting its `focusable`
option to `false` closes it and restores screen focus. It is drawn only once.
Invalid candidates leave the last good layout active.

## Settings

```json5
{
  title: 'documents',
  border: true,
  focusable: true,
  floating: {position: 'center', width: 90, height: 26},
  previewLines: 8,
}
```

| Layer of the UI | Keys |
| --- | --- |
| Pane settings | `title`, `border`, `focusable`, `floating` |
| Widget behavior | All other keys, according to the app's declared contract |
| Screen options | `title`, `panes` (per-pane settings), `floating` (optional pane names), `backToParent` |

`backToParent` is a boolean, default `true`. Setting it to `false` suppresses
the Escape request for the logical parent in `escapeEnter` and `shiftHjkl`.
It leaves widget cancellation and the `hl` profile's `h` binding intact.
See [embedded screens and overrides](#embedded-screens-and-overrides).

`focusable` defaults to `true`. For a status summary, use
`pane status { focusable: false }`: it stays visible but is skipped by keyboard
focus, mouse routing and the pane chooser, and cannot open as a float. The setting
uses normal pane/screen precedence and live reload. For example,
`screen home { panes: { status: { focusable: true } } }` enables it on one screen.
Focusability is independent of the widget kind; enabling it does not add actions.

Apps may expose arbitrary nested JSON5, including comments, trailing commas,
quoted/unquoted keys, hex numbers, `Infinity`, and `NaN`. A typed widget decoder can
restrict what it accepts. Using a framework table internally does not require an
app to expose table settings.

A screen-specific override looks like this:

```text
screen home {
  panes: {
    preview: {wrap: false},
  },
}
```

The screen inherits its existing layout because this declaration supplies no grid.

## Override priority

**Later layers win at each setting leaf.**

```mermaid
flowchart TB
    accTitle: Settings from lowest to highest priority
    accDescr: App pane defaults come first, then app screen settings, user pane settings and user screen settings.
    A[App pane defaults] --> B[App screen settings]
    B --> C[User pane settings]
    C --> D[User screen settings]
    classDef app fill:#203647,color:#d8f5ff,stroke:#81d4fa
    classDef user fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    class A,B app
    class C,D user
```

For one `wrap` setting:

| Declaration | Value | Effective on `home` |
| --- | --- | --- |
| App: `pane preview` | `true` | `true` |
| App: `screen home` → preview | `false` | `false` |
| User: `pane preview` | `true` | **`true`** |
| User: `screen home` → preview | `false` | **`false`** |

User-wide pane preferences intentionally outrank app screen defaults.
Objects merge recursively; arrays and scalar values replace. Omission inherits;
`null` is an explicit value, not deletion. Framework/widget defaults sit beneath
these four layers.

### Layout inheritance is all-or-nothing

| User screen declaration | Result |
| --- | --- |
| Settings only | Inherit the default layout and every responsive variant |
| Supplies a grid | Replace the default layout **and all variants** |

> [!WARNING]
> Replacing a screen's grid also replaces its responsive variants. Include the
> variants you want to retain in the new layout declaration.

A screen marked non-customizable in Rust ignores user-wide pane changes for that
screen and rejects a screen-specific user override.

## Table settings, when the app exposes them

The optional table adapter validates against the table's actual columns:

| Setting | Values |
| --- | --- |
| `filter.enable`, `sort.enable` | Boolean |
| `filter.location`, `sort.location` | `pane` or `screen` |
| `input` | `reserved`, `bottomBorder`, `bottomOverlay`, `floating` |
| `columns` | Ordered, unique, exact display names |
| `sort.column` | A displayed, sortable column |
| `sort.direction` | `ascending` or `descending` |

`Table::layout_settings(filtering)` opts into this contract. `Table::with_layout`
applies it; the host then applies the configured default to `Rows`. Disabled
sorting exposes neither choices nor a default control.

## Errors and limits

Unknown pane names, malformed grids, duplicate declarations/options, and unknown
screen options are errors. `app`, `pane`, `screen`, and `empty` are reserved names,
case-insensitively, even when quoted. App and widget decoders validate their own
keys. Errors retain source paths and positions, including nested settings and
array items.

[CLI and LSP name checks](../../../docs/lsp.md#check-names) warn about declarations
such as `Issues` and `issues` in the same namespace. These warnings are advisory;
intentionally distinct spellings stay legal and exact-name overrides add no warning.

Parsing is bounded to 1 MiB and 64 levels of nesting. Source positions use UTF-8
byte ranges and one-based line/character locations. Failed candidates do not
partially replace an active layout.

**Next:** [Wire this into an app](recipes/configuration.md) ·
[Validate and format](../../../docs/neovim.md) · [Shared model](../../../docs/architecture.md)
