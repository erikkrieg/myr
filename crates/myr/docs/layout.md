# Declarative layouts

The optional `layout` composition builds on the ordinary pane, focus, input,
table and router APIs. Applications can continue to place widgets directly.
A layout is immutable presentation configuration; it contains no widget, model,
request, filter, selection or draft state.

Panes may contain arbitrary application-specific widgets. Applications own the
settings each pane exposes; using a framework widget does not require exposing all
of its capabilities in configuration. `PanePatch` separates pane appearance from
an arbitrary JSON5 widget settings tree. The application registers the decoder and
validation for each widget; the framework does not enumerate widget setting names.
See the [ownership contract](architecture.md#panes-and-composition).

## Neovim highlighting

The framework includes a [Neovim runtime package](../../../docs/neovim.md)
for `.myr` files, including the temporary buffers opened by `:editConfig` and
its scoped variants. It highlights declarations, JSON5 settings, grids and size
conditions using the editor's colorscheme. Config editing loads it automatically
for a direct `nvim` command; install the package for ordinary `.myr` editing
outside the app. LSP features are separate.

## Rust construction

Register application-provided `PaneSpec`s in a `PaneCatalog`. Names are
case-sensitive, nonempty and distinct from `pane`, `screen` and `empty` (reserved
case-insensitively). IDs remain application-defined `PaneId`s. Declare outer
minimum dimensions, focus kind and a `WidgetSettings` contract. `Kind` controls
focus modes; it neither identifies a widget implementation nor exposes settings.
`WidgetSettings::new(defaults, decode)` accepts an application decoder/validator.
With `layout-config`, `WidgetSettings::typed::<Settings>(defaults)` uses Serde,
and `WidgetSettings::for_widget::<W>(defaults)` uses `W::Settings`. A settings struct
can derive `Deserialize` and use `deny_unknown_fields` to reject misspellings.
Validation runs on the final merged values, including for hidden panes, before a
configuration or reload candidate is published. Validators must be pure and thread-safe.

`PaneSettings::widget` retains both the source-aware `Options` tree and the decoded
settings. `get::<Settings>()` borrows the decoded value; `configure(&mut widget)`
applies it to a matching widget without replacing that widget or its state. Hosts
stage all fallible work before applying a reload across retained visits.

Framework utility panes can be registered with `HelpPane::spec(name, id)`,
`LogPane::spec(name, id)`, `HistoryPane::<Id>::spec(name, id)` and
`CommandDialog::<Route>::spec(name, id)`. They supply default titles, widget settings
and validation; an application file can override
their preferred presentation without implementing another widget. For example:

```text
pane help { title: 'help', input: 'bottomBorder' }
pane logs { title: 'diagnostics', filter: {enable: true} }
pane history { title: 'recent screens', floating: {width: 70, height: 18} }
pane commands { title: 'commands', floating: {position: 'bottom', height: 12} }
screen home [main help]
```

The app still supplies the `main` pane and constructs help contents, log snapshots,
history entries and command catalogs in Rust. Help groups, bindings, callbacks,
action availability, history navigation and log collection/storage are not layout
settings. `HelpSettings`, `LogSettings` and `HistorySettings` accept `filter.enable`,
`filter.location` and `input`; `CommandSettings` accepts `input`. Titles, borders and
`floating` remain pane settings. Custom widgets can expose a different contract.

For applications exposing table configuration, `Table::layout_settings(filtering)`
is an optional contract. Its `TableSettings` are applied with `Table::with_layout`.
It derives columns and sort policies from the actual table. A custom widget can use
a table internally while registering completely different settings.

`ScreenSpec::new` allows customization by default. `ScreenSpec` supplies a name, settings, default `GridSpec`, ordered responsive
variants and an application-owned `customizable` restriction. Grids have equal
row/column tracks; repeated pane names must form a single filled rectangle.
`empty` is a stateless, borderless, unfocusable filler cell; separate empty cells
need not form one rectangle. Every grid needs at least one real pane.

`resolve` returns a `Configuration` only after all screens and variants validate.
The first matching condition wins; otherwise use the default. Conditions compare
terminal `cols` or `rows` with integer bounds using `<`, `<=`, `>` or `>=`, composed
with AND/OR. The host supplies terminal size separately from the content rectangle
so header/footer reservations do not change responsive thresholds.

`Layout::arrange` returns existing `focus::Target`s, updates visible focus bounds
and recovers focus if its pane disappeared. Shared grid edges distribute remainder
cells without overlap or gaps. An undersized pane returns `TooSmall`; the host can
show that message instead of silently clipping essential controls. Before arranging, clear row hit regions with `Rows::clear_row_areas` for tables
that may disappear or fail minimum-size validation. Clear form/preview focus
areas too, so hidden widgets cannot react to clicks at their previous positions.
Hidden pane state remains owned by the host. Layout never destroys or recreates it on resize.

## Settings and precedence

From lowest to highest priority:

1. Application pane defaults.
2. Application screen-specific pane overrides.
3. User-wide pane overrides.
4. User screen-specific pane overrides.

This order is centralized in `resolve`. Widget validation rules are application
policy and cannot be enabled or disabled by a user override. A noncustomizable application screen
ignores user-wide settings and rejects explicit user screen overrides.

An existing screen override without a layout inherits its default and every
variant. Supplying a layout replaces the default and all variants together.
New screens require a layout; an empty grid is invalid, not a reset operation.
Nested objects merge by leaf; arrays and scalar values replace entirely. Omission
inherits. Removing an explicit setting restores inheritance. `null` is a literal
value, not a reset operation; the widget decides whether to accept it. JSON5 numeric
spelling is preserved, including hex, large integers, `Infinity` and `NaN`.

Each explicit setting records its source range and layer, including array items.
Typed decoding reports the original offending value, not a generated merged-file
position. Custom validators can use `Options::path`, `error` and `Error::related`
for cross-setting constraints. In the optional table adapter, validation checks
columns and sort settings originating in different layers. A sort column must be displayed and sortable. Errors retain the sources
of conflicting settings. Disabling sorting removes sort choices and the default
sort from the projected table. Apply settings with `Table::with_layout` to a fresh
application table, then sort its row state using the resulting default.

## Routes and state ownership

Configured screen names are owned strings. They can be parameters of a single
registered `ScreenDefinition`, just like record IDs. Route equality must include
the name. This avoids static string allocation and keeps goto, destination
completion and retained history on the existing router.

Each visit constructs independent pane presentation state. Shared application
models may supply several panes or screens without belonging to the layout or
visit. Floating panes remain ordinary host compositions and do not add history.

Run `nix develop --command just ui-layout` for the synthetic example.
It demonstrates a spanning table, responsive panes, filtering, configured table
sorting, destination completion and retained history. The separate `Table only`
screen has independent selection/filter state. `?` opens contextual help.

## Optional file syntax and loading

Enable the `layout-config` Cargo feature for `parse`, `read` and `load`. Rust construction
needs no parser dependency. This feature is separate from the `json5` syntax
highlighter. Applications explicitly choose the configuration path; the library
does not discover files or inspect environment variables. File watching is a
separate opt-in composition; no configuration API writes source files.

```text
pane table {
  filter: { enable: true, location: 'pane' },
  input: 'bottomBorder',
  sort: { column: 'Value', direction: 'descending' },
}
screen Overview { title: 'Configured overview' }
screen 'My overview' { panes: { table: { columns: ['Value', 'Name'] } } } [
  table summary
  table notes
] (cols < 100 && rows >= 30) || cols < 70 [
  table
  summary
]
```

Each nonempty layout line is a grid row; whitespace separates cells. Single-word
names may be bare; names containing spaces require JSON5 quotes. Options use JSON5
objects, including single/double quotes, comments and trailing commas. Layouts use
square brackets, not JSON arrays. Conditions support parentheses, with `&&` binding
more tightly than `||`. Declaration keywords are lowercase. Duplicate declarations,
and duplicate options are errors, including inside arbitrary widget objects.
Unknown screen options are errors; widget option names are validated by their
registered contract.

Pane appearance reserves `title` (string) and `border` (boolean). Every other key
in the pane block belongs to the widget. For example, a custom widget can expose
`groupBy`, nested `badges`, or a `columns` object unrelated to table columns.
Nested widget objects may use any JSON5 property names.

The optional table adapter recognizes these widget options:

| Table widget option | Value |
| --- | --- |
| `filter.enable` | Boolean, subject to the pane's filtering capability |
| `filter.location` | `pane` or `screen` |
| `input` | `reserved`, `bottomBorder`, `bottomOverlay`, or `floating` |
| `columns` | Ordered array of actual column names; replaces the inherited array |
| `sort.enable` | Boolean; false disables table sorting |
| `sort.location` | `pane` or `screen`; hosts place the sort interaction in that scope |
| `sort.column` | Name of a displayed, sortable column |
| `sort.direction` | `ascending` or `descending` |

Screen options are `title` and `panes`; the latter maps existing pane names to
pane options. Hosts apply decoded settings through their widgets; configuration
never performs actions or owns model data. In the optional table adapter, column
names are exact, case-sensitive display titles and must be unique within a table.

`parse(name, text)` returns a `Document` containing unmodified source text,
declaration byte ranges, source-aware overrides and nonfatal warnings for empty `pane`
options. Hosts choose where to present warnings; the loader prints nothing. Per-setting locations include UTF-8
byte ranges and one-based line/character columns. `Document::resolve` combines it
with Rust app defaults. `load(path, panes, screens)` reads UTF-8, parses and resolves,
returning both the original document and complete configuration.

For application and user files, `read(path)` returns a document without assigning
its layer. `application_document.application(&registered_panes)` creates an
`ApplicationDefinition`: its global pane declarations overlay registered widget
defaults, and its screen declarations supply complete application screens. Every
application screen requires a layout. The application file is the screen catalog;
it does not silently inherit a separate Rust screen catalog. Widget settings
contracts still come from Rust. Hosts can set each definition's `customizable` policy before
calling `ApplicationDefinition::resolve(&user_document.overrides)`. That resolver
uses the same four-layer order, validates the combined settings and preserves each
leaf's file location and application/user layer. It never flattens sources or
writes either document. Missing files,
malformed options and final semantic conflicts are errors; no partial configuration
is published. Input is bounded to 1 MiB and 64 nesting levels. Live reload retains
the previous configuration when reading, parsing or resolution fails.

## Trying application and user edits

The application source and user file have different lifetimes:

- [app.myr](../examples/layout/app.myr): application pane defaults, screens
  and responsive layouts, embedded with `include_str!` when the binary is built.
- [user.myr](../examples/layout/user.myr): user overrides; initially only
  commented examples, so everything inherits. Read from disk on startup and watched
  while the example runs.

Editing `app.myr` requires rebuilding the binary; `just ui-layout` does that
automatically. Save user-file edits while the TUI is running to apply them live.
For example, change the `Overview` grid in `app.myr`, then uncomment the title
override in `user.myr`: the title changes while the edited grid remains inherited.
Uncomment the user-wide sort direction to override the app's `Table only` direction.

```sh
nix develop --command just ui-layout
nix develop --command just ui-layout --no-user-config
nix develop --command just ui-layout --user-config /tmp/user.myr
nix develop --command just ui-layout --rust-defaults
```

`--no-user-config` shows application defaults alone. `--rust-defaults` retains the
original Rust composition and skips both default files; an explicit `--user-config`
can still override it. `--config` remains an alias for `--user-config`. An initially missing user file inherits application defaults and may be created by
an edit command. Invalid existing files fail before entering the example. The example opens `Overview`
when present, otherwise the first screen by name. An empty screen catalog is a
reported error, not a panic. `--help` prints the actual default file paths.

The more involved user-override sample is still available:

```sh
nix develop --command just ui-layout --user-config crates/myr/examples/layout/example.myr
```

Then `:goto My overview` opens its new screen. The example also demonstrates a
settings-only override and a complete layout replacement. Reordering columns keeps
the original display formatting and typed sorting; it does not compare rendered
strings. Input presentation uses the existing `InputRegions`/`InputLine` components.

Editor write-back, app-wide settings syntax,
explicit track sizing, persisted view state and user-defined pane/widget
implementations are outside this core. Fixed/floating task compositions remain
available through the ordinary APIs; this grammar describes fixed grid panes.


## Live user configuration

`ConfigWatcher` is an optional composition in `layout-config`. Supply an explicit
user path, the embedded `ApplicationDefinition`, and `WatchOptions`. A worker reads
bounded UTF-8 snapshots, compares content (not just timestamps), debounces edits,
parses and resolves the entire candidate. Defaults poll every 100 ms and require
200 ms of stable content. Reopening the path handles atomic editor saves and file
replacement. Missing/unreadable files produce errors; they never mean empty overrides.
Recreating a file resumes automatic reload.

`take_update` is nonblocking and returns the latest complete `Reload` or a sourced
`Error`. The mailbox holds at most one result. `Reload` includes the parsed document,
warnings and effective configuration. The worker emits no terminal output. Hosts
consume it on their event loop, prepare their view updates, then swap configurations
only after preparation succeeds. They keep the last good state on error. Model data,
drafts and widget instances are never owned or replaced by the watcher.

`WatchOptions::allow_initial_missing` lets a host treat an absent optional user
file as empty overrides until it has existed once. It defaults to false. Later
removal still reports an error, so a partial save cannot silently reset the UI.

`request_reload` rereads immediately, bypassing debounce. `poll_interval: None`
disables automatic reads after the initial load; manual requests still work. Hosts
can omit the watcher altogether. Dropping it disconnects its request channel; it
stops after any current filesystem operation, without blocking application shutdown.

The layout example demonstrates these policies:

- Existing visits keep their filter, stable selection, marks, scroll position and
  focused pane. Geometry changes clamp the viewport as needed. Changing the configured
  sort reorders rows while preserving the selected identity.
- Removing a pane hides its retained widget state. Restoring it restores that state.
  `Focus::replace_targets` preserves a surviving focused target, otherwise selects
  the first target; arranging the new grid selects a visible target after resize.
- A removed user-defined screen disappears from new `goto` destinations. Existing
  visits keep their last resolved layout and state, display `removed from config`,
  and remain available through history. Restoring its name updates those visits.
  Reload never adds a history entry, navigates, saves or discards a draft.
- Valid edits wait until an active filter or floating dialog closes, so typing,
  filter cancellation and completion choices remain consistent. The latest delivered
  candidate replaces any earlier queued candidate. Errors are reported immediately.
- A nonmodal Configuration error pane preserves the last good view. Click it or use
  `:configErrors` for the standard scrollable, filterable diagnostic viewer. Fixing
  the file clears the error when the new configuration applies.

Use `--no-watch` for startup + manual `:reloadConfig` behavior. `--no-user-config`
loads only embedded defaults and starts no watcher. Initial invalid files still fail
before terminal entry; live failures are handled inside the TUI. A malformed app
source is an application build defect; editing that embedded source always needs a
rebuild. The watcher does not monitor application source or infer config locations.

Other hosts may choose a different removed-screen or interaction policy. Preserve
dirty drafts and in-flight writes explicitly before retiring any view. Keep this
reconciliation in the host; layout configuration supplies geometry/settings, not
models or an alternate router.

## Fixed and floating instances

Register every application pane in `PaneCatalog`, including help, logs, command
entry and other transient tools. Its settings resolve for every screen even when
its name is absent from the grid. An application action should focus the existing
instance when that pane is placed in the current grid. Otherwise, the same content
can use its configured floating placement:

```text
pane help { floating: {position: 'center', width: 90, height: 26} }
pane logs { floating: {position: 'bottom', height: 12} }
screen overview [table help]
```

`floating.position` accepts `center`, `bottom` or `fill`. Width and height are
positive terminal-cell counts, clamped to the available area. Bottom placement
uses the full width; fill uses the full area. These are pane appearance options,
separate from widget settings, and merge independently through the same four layers.
Grid placement takes priority while the pane is present in the selected variant.
Hosts retain instance state and supply context; a pane without required context
renders an empty state. Layout must not reject an otherwise registered pane merely
because an application's original screen omitted it.

Command, choice, file and period compositions expose `render_content` so a host can
supply the pane frame, focus and placement without adding a second border.


## Editing user configuration

The example exposes these commands when a user file is configured:

| Command | Editor target |
| --- | --- |
| `:editConfig` | Application-wide override buffer, with all registered panes/screens |
| `:editPaneConfig` | Focused pane's `pane NAME {}` block, across screens |
| `:editScreenPaneConfig` | Focused pane inside `screen NAME { panes: {...} }` |
| `:editScreenConfig` | Current screen's settings, layout and variants |
| `:discardConfig` | Discard a retained failed draft after closing its editor |

Each command opens a private temporary file showing the active configuration for
that scope. Settings are editable, pretty-printed JSON5, including nested widget
values; screen buffers include their active grid and variants. Pane-wide edits
show the pane defaults across screens, while screen-pane edits show the effective
values on that screen. Comments explain scope and save behavior, not commented-out
settings to copy. The language has pane and screen declarations, without an `app` block.

Saves compare parsed values and layouts with the last successfully synchronized
buffer. Only changes update user overrides; unchanged inherited values and layouts
are never copied into the user file. Whitespace, comments and property order alone
do not create overrides. Removing a setting removes its override; changing a value
back to its inherited value does the same. Existing explicit overrides that were
not edited remain intact. A changed grid replaces the layout and all variants.

Unrelated source bytes and existing comments, symlink targets and permissions are
preserved. Edits to guidance comments are not persisted. Pane-on-screen edits
preserve sibling panes, screen options, grids and variants. Opening and closing
an untouched buffer makes no file changes.

Invalid saves and concurrent changes to the destination are rejected. The last
good file/layout remains active, and the draft stays available. Reopen the same
scope to correct it; diagnostics appear as comments in the reopened buffer.
Switching scopes while a failed draft is retained requires `:discardConfig` first.
That command discards only the draft, never previously synchronized saves.
If the existing file is invalid, use `:editConfig` to repair it in a buffer.

Set `EDITOR` (or `VISUAL` if unset). Terminal editors receive `+LINE FILE`:

```sh
EDITOR='nvim -f' nix develop --command just ui-layout --user-config /tmp/ui.myr
```

A direct `nvim` command (including an absolute path and additional arguments)
loads the framework's bundled highlighting for the scoped buffer by default.
The runtime files live beside the draft and are removed with it; no plugin
installation or personal editor configuration changes are needed. Your init,
colorscheme and explicit filetype/syntax choices are respected. Set
`TUI_EDITOR_HIGHLIGHT=0` to disable this behavior. Wrapper commands and other
editors are unchanged. This applies to all config scopes and all editor hosts.

Commands are split into quoted arguments, never evaluated by a shell. For another
editor's location convention, use `{file}`, `{line}` and `{column}` argument
placeholders, for example `EDITOR='code --wait --goto {file}:{line}:{column}'`.
GUI editors must wait until editing is finished. Inside Zellij or Rex, the editor
opens in a floating terminal in the originating tab/window; live reload keeps
running underneath. Outside those hosts, or if launch fails, the TUI suspends and
restores terminal modes on return. A final reload runs even with `--no-watch`.
Set `TUI_EDITOR_MODE=suspend` to always use the original behavior, or `auto`
(the default), `zellij` or `rex` to choose a host. `TUI_ZELLIJ` and `TUI_REX` can
supply a CLI path when it is not on PATH. An unsupported host version falls back
to suspend. Tested with Zellij 0.45.1 and Rex 0.1.0-preview.21 (API revision 18).
A failed editor exit is reported without undoing valid synchronized saves. While
a floating editor is open, buffer saves are checked every 250 ms and must remain
stable across two checks before synchronization, to debounce partial writes. Suspended
editors sync on return; both modes perform a final sync, including nonzero exits.

Hosts use `ConfigEditor` with `edit_commands`, `EditScope::from_command`, and the
`take_editor_request` / `editor_finished` terminal hooks. The session owns its
`EditBuffer`, prevents overlapping editors, retains invalid drafts, and supports
polling for live saves and final synchronization. Applications choose paths and
scope, request reload after saves, and present errors. Keep logical pane names
separate from widget input IDs and capture the intended pane before focusing a
docked command menu. These operations never save or discard domain-model drafts.

## File validation

`ApplicationDefinition::validate_file` returns the parsed document, warnings and
resolved configuration. It checks the same application catalog and widget settings
as reload, including unknown panes, invalid geometry and invalid sort/column settings.
Hosts retain their own additional policy. Validation never creates or edits files.

```sh
nix develop --command just ui-layout --check --user-config /tmp/ui.myr
```

The example checks against its embedded application (or `--rust-defaults`).
Validation fails for a missing file. Warnings alone do not fail validation. This command does not format files or start a language server.
