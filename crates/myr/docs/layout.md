# The `.myr` language

[Documentation](guide.md) / Configuration

<details>
<summary>Table of contents</summary>

- [Read your first layout](#read-your-first-layout)
- [Application settings](#application-settings)
- [Grids](#grids)
  - [Size tracks and add gaps](#size-tracks-and-add-gaps)
  - [Adapt to terminal size](#adapt-to-terminal-size)
  - [Nest independent grids](#nest-independent-grids)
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

## Application settings

Use one unnamed `app` block per file:

```text
app {
  startScreen: 'home',
  banner: 'My workspace',
}
```

| Key | Owner | Meaning |
| --- | --- | --- |
| `startScreen` | Myr | Exact screen name, or `null` to use the host's startup choice |
| All other keys | Application | Arbitrary JSON5, validated by the app's settings contract |

`banner` is an example of an app-defined key, not a built-in Myr option. Application
settings do not become pane or widget defaults.

**Priority:** Rust contract defaults → embedded `app` block → user `app` block.
Objects merge recursively; arrays and scalars replace. Omission inherits. A missing
`startScreen` defaults to `null`; an explicit `null` clears an inherited screen
choice. Names are checked against the complete resolved screen catalog, including
user-defined screens. Unknown names reject the configuration.

| When a setting changes | Effect |
| --- | --- |
| `startScreen` | Used when the host creates its first visit; reload never navigates |
| Custom app setting | The host decides whether to apply it live or on the next launch |
| Invalid app or widget setting | Reject the whole candidate; retain the last good configuration |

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

Cells can also reference a [local group](#nest-independent-grids), giving that
rectangle its own grid. Groups share the same model as Rust `GroupSpec` values.

### Size tracks and add gaps

Put an optional JSON5 sizing block **first inside each grid**:

```text
screen workspace [
  { columns: [28, '1fr'], rows: [3, '1fr'], columnGap: 2, rowGap: 1 }
  header header
  notes  table
] cols < 90 [
  { rows: [3, '1fr'], rowGap: 1 }
  header
  table
]
```

The header spans the full width and stays three cells high. Below it, `notes`
stays 28 cells wide and `table` fills the remaining width. The narrow variant
omits `notes` and gives the table the full width. Register these panes in the app
before using the example.

| Grid option | Values | Default |
| --- | --- | --- |
| `columns` | One track per grid column | Equal flexible tracks |
| `rows` | One track per grid row | Equal flexible tracks |
| `columnGap` | Integer cells between columns, 0–65535 | `0` |
| `rowGap` | Integer cells between rows, 0–65535 | `0` |

A track is either a **fixed cell count** (`28`) or a **flexible weight** (`'1fr'`).
Counts and weights are positive integers up to 65535. For example, `'1fr'` and
`'2fr'` split the space left after fixed tracks and gaps in a 1:2 ratio. Cumulative
boundaries round down to whole cells, keeping adjacent tracks aligned. If every
track is fixed, unused space remains at the right or bottom.

Gaps appear only between tracks, not at the outer edges. A spanning pane covers
its internal gaps. Sizes include pane borders and padding: a bordered pane with
one content line normally needs at least three rows.

Each responsive grid has its own sizing; omitted options use the defaults above,
not the preceding variant's options. Sizing travels with the complete layout when
[overriding a screen](#layout-inheritance-is-all-or-nothing). Scoped config editing
keeps unchanged sizing inherited; valid changes take effect through the app's
normal configuration reload.

> [!IMPORTANT]
> Unknown sizing keys, incorrect track counts and invalid numbers are errors.
> Fixed sizes plus gaps must fit the terminal coordinate limit. At render time,
> Myr returns `ArrangeError::Grid` if they exceed the available area, or
> `ArrangeError::Pane` if an allocated pane is below its declared minimum.
> Minimums do not silently change weights or shrink fixed tracks. Supply a smaller
> responsive layout when needed.

The same definition is available without a config parser:

```rust
use myr::layout::{GridSpec, LayoutSpec, Track};

let layout = LayoutSpec::new(
    GridSpec::rows(&[&["header", "header"], &["notes", "table"]])
        .with_columns(&[Track::Fixed(28), Track::Flex(1)])
        .with_rows(&[Track::Fixed(3), Track::Flex(1)])
        .with_gaps(2, 1),
);
```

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

### Nest independent grids

Declare a `group` **inside its containing grid, after all cell rows**. Reference
its name in those rows, just as you would place a pane:

```text
screen workspace [
  { columns: ['1fr', 28], columnGap: 2 }
  work side

  group work [
    { rows: [8, '1fr'], rowGap: 1 }
    records
    details
  ] rows < 13 [records]

  group side [
    { rows: ['1fr', 6], rowGap: 1 }
    summary
    activity
  ] rows < 11 [summary]
]
```

Register the four leaf panes in the app. `work` and `side` are geometry-only names;
they add no widgets, focus stops, or settings layers. The left and right columns
now divide their height independently.

| Rule | Behavior |
| --- | --- |
| Scope | A group is visible only to cells of the grid containing its definition |
| Identity | Names are case-sensitive, unique in that grid, and cannot shadow a catalog pane |
| Placement | Every group must be placed; repeated cells must form a filled rectangle |
| Child variants | Test the rectangle allocated to that group; first match wins |
| Sibling membership | A pane cannot appear in two sibling regions, including their alternatives |
| Settings | Size each child with the JSON5 block inside its grid; groups have no settings block |

Groups can contain further groups. Separate grids, including responsive variants,
may define the same group name independently. There are no references to a group
in another grid. To reuse a pane in different arrangements, put those alternatives
in one layout rather than two siblings.

`group` is contextual: it starts a declaration only when followed by a name and
`[`. Existing flat cells such as `[group rows]` remain valid. Names may be quoted;
comments and whitespace can separate declaration tokens.

The formatter indents child grids and preserves comments. The LSP offers local
group completion, symbols, hover, definition and references; Neovim highlights
the same syntax. [Scoped editing](recipes/editing-config.md) shows the active tree.
An unchanged save inherits; a geometry edit replaces the whole tree and its variants.

See [the equivalent Rust API and host integration](recipes/grid-groups.md).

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
moves into the grid or is removed from screen membership. It is drawn only once.
Invalid candidates leave the last good layout active.

## Settings

```json5
{
  title: 'documents',
  border: true,
  floating: {position: 'center', width: 90, height: 26},
  previewLines: 8,
}
```

| Layer of the UI | Keys |
| --- | --- |
| Pane appearance | `title`, `border`, `floating` |
| Widget behavior | All other keys, according to the app's declared contract |
| Screen options | `title`, `panes` (per-pane settings), `floating` (optional pane names) |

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
flowchart LR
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

Files are bounded to 1 MiB. JSON5 allows 64 nesting levels; layouts allow 16 child
group levels, 4096 regions and 65536 cells across all variants. Source positions use UTF-8
byte ranges and one-based line/character locations. Failed candidates do not
partially replace an active layout.

**Next:** [Wire this into an app](recipes/configuration.md) ·
[Validate and format](../../../docs/neovim.md) · [Shared model](../../../docs/architecture.md)
