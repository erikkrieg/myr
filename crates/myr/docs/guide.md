# Framework guide

A reusable, unpublished Ratatui library with synthetic standalone examples. It has no
application, database, encryption, finance, or fzf dependency.
The playground is a synthetic host for these public components.

See [UI styling reference](ui-styling.md) for semantic roles, component
appearance, focus/selection states and the styling review checklist.

See [Framework architecture](architecture.md) for screen definitions, typed
routes, history, panes and host/library ownership.

## Run the playground

From the Myr checkout, inside `nix develop`:

```sh
just ui-playground
just ui-playground --rows 10000
just ui-playground --no-color
just check
```

Or launch directly from an ordinary shell:

```sh
nix develop --command just ui-playground
```

Only the framework and example are built. Sample records reset on exit.
External editing uses disposable
temporary files.
The default is 500 rows, so the Table scrolls in ordinary terminal sizes.
Try `G` for the last row, `gg` for the first, and
`Ctrl-d`/`Ctrl-u` for half-page scrolling. The Table footer shows the current row position.
`--rows 0` exercises the empty state. The example is the place to QA and iterate
on interactions before adopting them in your application.

## Widgets inside panes

`Widget` defines rendering, key/mouse/paste and action events, typed messages,
keybinding discovery, and typed settings. Implement it for application content;
`Table::view`, `TextView`, `FormSession`, and `Editor` implement the same contract.
A pane supplies geometry, borders, controls, footer and focus. Widgets retain
presentation state and send messages to the host for navigation, loading or saving.
Domain models and persistence stay independent of pane geometry.

Enable the optional `derive` feature to forward the contract to one field:

```rust
use myr::{Widget, text::TextView};

#[derive(Widget)]
struct Notes<'a> {
    #[widget]
    content: TextView<'a>,
}
```

Compose with `Pane::new("notes").focused(true).with_widget(notes)`, then call
`draw(frame, area, theme)`. An owned widget remains in `pane.widget`; a borrowed
`&mut widget` lets the host retain it separately. `Pane::event` gates delivery by
focus. The host chooses the recipient and handles returned messages. For custom
rendering alone, `widget::Draw` accepts a closure receiving the frame and widget
view. Existing lower-level component APIs remain available for custom compositions.

Settings are explicit opt-ins. A widget may use a table internally while exposing
only its own JSON5 options. Register `WidgetSettings::for_widget::<W>(defaults)`
with the layout catalog, then apply validated settings using
`resolved_pane.widget.configure(&mut widget)`. See the
[settings reference](layout.md#rust-construction) for typed and custom decoders.

## Declarative layouts

`layout` composes validated grids and responsive variants with the ordinary panes,
focus and router. The optional `layout-config` Cargo feature adds the small file
grammar and JSON5 settings loader; it is independent of JSON5 syntax highlighting.
See [Declarative layouts](layout.md) for settings, precedence and ownership.

```sh
nix develop --command just ui-layout
nix develop --command just ui-layout --user-config /tmp/user.myr
nix develop --command just test-ui-layout
```

The example embeds [app.myr](../examples/layout/app.myr) in the binary and reads
[user.myr](../examples/layout/user.myr) at startup. Application edits require
a rebuild (`just ui-layout` handles it); saved user edits apply live. Invalid edits
keep the last good layout and appear in a diagnostic pane (`:configErrors` for
scrolling/filtering). `--no-watch` disables automatic reload; `:reloadConfig` reads
explicitly. `--no-user-config` shows application defaults alone;
`--rust-defaults` runs the original Rust composition without the default files.
The example uses synthetic data. Explicit config editor saves update only the selected user file.
Its user-defined screens are goto destinations, with independent state per visit.

## Date and period picker

Enable the optional `period-picker` Cargo feature. `period::PeriodPicker` composes
existing forms, a preset select, contextual help and the shared theme; it returns
`Pending`, `Apply(Range)` or `Cancel`. Supply the current range, calendar context
and a `Vec<Preset>` (or `calendar_presets()`). Forward key, paste and mouse events,
and render it in any host-chosen pane or floating layout.

`just ui-playground` enables the feature. Use `:period` to try it with a fixed
synthetic reference date of 2026-09-18. Confirmation displays the frozen range;
reopening retains it and selects a preset when its resolved dates match.
In Normal mode, `:w` applies while keeping the picker open; `:wq` applies and closes.
The component uses synthetic data. Run the focused
terminal checks with `just test-ui-playground --workflow period`.

The separate `myr-period` crate owns the [grammar and calendar semantics](../../myr-period/README.md).
It requires explicit context and has no UI, clock, filesystem or network access.

## Background loading and saving

Run `just ui-background` inside `nix develop` (or
`nix develop --command just ui-background`). It uses the same public router,
panes, forms, tables, inputs and shared command/history compositions as the
playground. It uses in-memory records.

- Enter opens a record screen. Record and Context panes load independently.
  Birch takes 10 seconds to load; Cedar's first record load fails. The other pane continues.
- A compact spinner, Loading/Refreshing label and elapsed seconds appear on the
  right of each loading pane's title. They disappear when the read ends; refresh
  keeps the previous data visible. Failures show a red `! Failed` in the title
  and the error in the body; retry clears the failure status.
- `:r` / `:refresh` reload the focused pane on `record <id>` screens. Open
  `:goto screenRecord 1` to try the same commands reloading both data panes.
  The bare `r` shortcut follows that screen's refresh scope. `c` cancels only the
  focused pane's read. Use Tab or `p` and spatial motions to change panes.
  Late replies cannot overwrite another pane or visit. Forms do not offer refresh.
- `e` opens a form. `i` edits, Escape leaves Insert mode, and `s`/`:w` saves.
  Navigating with `:goto records` during a save leaves the write attached to the
  original history visit. `:history` restores that form with its saved revision.
- `:logs` opens the shared log viewer with recent synthetic load/save errors.
  It updates live, retaining the active filter and scrolled entry.
  This example retains 100 entries in memory and never writes a log file.
- `:failSave` makes the next save fail once; the draft remains for retry.
  `:externalChange` simulates another writer. Dirty forms retain their base
  revision and conflicting saves fail. `:discard` asks before replacing a draft
  with the newer saved model.
- `?` shows available keys. `:goto` completes destinations; `/` filters lists.
  `q` refuses to exit with retained unsaved drafts. Ctrl-C is forced exit.

This small worker example is keyboard-only; the main playground demonstrates
mouse, scrolling and terminal-editor integration. All records reset on exit.
The worker, revision checks and write policy are application code; independent
`Resource<T>` values belong to pane state, not the router.

## What the playground demonstrates

The two screens have the same widgets and independent data. Screen Mode reserves
an input row at the bottom of the screen; Pane Mode reserves one inside each pane.
Pane titles name framework components, not application features.

The screen header contains breadcrumbs and screen navigation; the screen footer
contains only the mode. Shortcut discovery belongs in `?` and meaningful UI
controls such as pane titles, sort and filter labels; Help has no shortcut footer.
Press `?` for keybindings grouped by focused pane, screen
and application, then by task (Movement, Selection, Search, Display, Editing and
Navigation). Help comes from the active keymap and combines alternate keys for
the same action. It is a focused floating pane: use `j/k`, arrows,
`Ctrl-d/u`, `gg/G` or the vertical wheel to scroll. `/` filters keys, descriptions,
task groups and scopes; Enter keeps the filter, Escape restores the prior filter
and scroll position. Input follows the screen's configured placement. Normal Escape
closes Help and restores the originating pane. Pane hotkeys belong to the screen group;
history and mode navigation belong to the application group. Empty groups are
explicit. Applications can still render arbitrary header/footer content and use
the framework's compact shortcut helper; this is the playground's design choice.

| Pane | Demonstration |
| --- | --- |
| Table | 500 rows, scrolling, multi-selection, filtering, sorting, totals and history restoration |
| Text preview | Wrapped, scrollable text following the table cursor |
| Bar chart | Filtered data visualization and focus without record actions |
| Text viewer | A record detail screen with scrollable text |
| List | Single selection and filtering, with Enter adding a history entry |
| Form / $EDITOR | The same editing widgets in a floating pane or full screen |

## Try these interactions

A short navigation tour: press `Enter` on a record to open its details screen.
Open a related record, then use `h` to return to the parent example screen.
Related records are siblings. `l` opens the current item just like Enter.
Use `:history`/`:h` to restore a previous visit with its retained state.
Run `:floatingDetails` to inspect the current record in a floating screen; `h` or Escape closes
it without adding a history entry. Enter in the floating screen opens the full
screen. A new visit after Back replaces the forward branch only when it contains
no protected draft; otherwise revisit that draft to save or discard it.

| Keys | Behaviour |
| --- | --- |
| `j` / `k`, `gg`, `G` | Move through rows or jump to either end |
| `1` / `2` in Normal mode | Open the named root screen, preserving table state; history retains the previous screen |
| `:history` / `:h`, Enter | Open a floating history list; `/` filters, Enter restores a visit without clearing Forward |
| `:goto`, Enter | Complete a destination; Tab fills it, arrows choose, Enter opens |
| `:goto record 18` | Open the parameterized record screen in the current example |
| `:goto screenMode` / `:goto paneMode` | Open either root using the same router as its navigation link |
| `Enter` on a record | Visit its full details screen; focus does not jump to the inline preview |
| `h` in Normal mode | Visit the logical parent; no-op at roots; closes floating tasks first |
| `l` in Normal mode | Open / accept the current item, exactly like Enter |
| `:floatingDetails` | Open floating record details, with Enter to open as a full screen |
| `Ctrl-d` / `Ctrl-u` | Move half a visible page |
| `Space` | Toggle a mark; marked names stay magenta even on the lavender focused row (bold in monochrome) |
| `V`, motions, `Space` | Mark an inclusive range; Escape abandons only that range |
| `/`, type, `Enter` | Filter the table; Escape restores the previous filter and position |
| `s` | Choose any column and ascending/descending order; marks and the current record stay selected |
| `f` | Native fuzzy search with prompt, results and preview |
| `Ctrl-j` / `Ctrl-k` in search or commands | Move the current result while continuing to type |
| `Tab`, `Space`, `j`, `Space`, `Enter` in the picker | Focus results, mark multiple items and choose them together |
| `p` | Enter Pane mode; `hjkl` / arrows move focus, `Tab` cycles, `p` / `Enter` / `Esc` finishes |
| Vertical wheel / trackpad | Scroll the pane under the pointer without changing keyboard focus |
| Left click | Open the clicked row like Enter; focus pane chrome; activate buttons |
| Shift-drag | Select terminal text while click reporting is enabled |
| `Tab` / `Shift-Tab` | Cycle the current task's focusable panes |
| `:` | Enter commands in the reserved screen or pane input row |
| `?` | Focused contextual help; `/` filter, `j/k` or wheel scroll, `gg/G` ends |
| `e` / `E` on a record | Open the Form widget in a floating pane / full screen |
| `x` / `X` on a record | Open the $EDITOR widget in a floating pane / full screen |
| `e` / `Enter` in the $EDITOR widget | Launch the configured editor, then return to the draft preview |
| `j/k` / arrows in a form's Normal mode | Move between fields and the Save button; stop at the first/last control |
| `i` / `Enter` in an input pane | Enter Insert mode; Escape leaves Insert without discarding |
| `s`, `:w` or `:save` in an editor | Validate and save in memory, keeping the editor open |
| `Enter` on `[ save ]` or clicking it | Save the form; the bold lowercase `s` indicates its hotkey |
| `:wq` in an editor | Validate, save and close; validation errors keep the draft open |
| `Esc` in Normal mode | On the main screen, clear marks and stay; close a floating task first, guarding a dirty draft |
| `q` on the Table pane / `Ctrl-c` anywhere | Quit |

Tables use a muted lavender focus background, bold primary text and a magenta
right-half-block marker in the border cell. The focus background fills the inner
padding to join the marker to the row. Marked names remain magenta. No table column is
reserved for the marker; text alignment stays unchanged. Monochrome keeps the
white focus background. Select options and focused buttons use the same highlight
as table rows. The table shows visible-row totals and a hidden-mark count. Its chart uses the
same filtered records. At narrower widths the preview moves below the table;
small picker layouts omit the preview. Numeric columns are not silently
truncated. Clicking an enterable row selects that record and invokes its Enter
action after a 200 ms pause, making the focused row visible before navigation.
Further keyboard input, scrolling or focus changes cancel the pending open;
another row click replaces it. Keyboard Enter remains immediate. Clicking pane chrome or non-enterable content only changes focus, including
scrollable record previews.
The chart and the picker's scrollable preview can also take focus. Use Shift-drag for native text
selection (the override modifier depends on your terminal), or start with
`just ui-playground --no-mouse` to keep ordinary drag selection. Vertical wheel/trackpad events scroll the hovered pane; horizontal gestures and
drag events never navigate history or change focus.

The search is a deterministic subsequence matcher with word-boundary and
adjacency ranking, not typo correction. It launches no external UI or subprocess.
Applications can use their own matching engine and supply the resulting IDs to
`Rows` instead.

Edits act on marked records, including hidden marks, before falling back to the
cursor row. These examples support one record at a time: multiple marks or a
multi-row visual selection produce a clear rejection without changing the
selection or data. A single mark targets that record even if the cursor is
elsewhere. Detail screens act on their own record or focused related-record row.

## Optional pane hotkeys

The playground bolds `T` in **Table** and `w` in **Text preview**, without underlines.
Press those letters in Normal mode to focus the corresponding pane. Both main screens use the same pane hotkeys. Filtering,
command entry and editing continue to treat these letters as text.

Declare each focus scope's pane titles and optional shortcuts together:

```rust
use myr::{focus::PaneId, pane::Pane, pane_set};
let panes = pane_set![
    (PaneId("table"), "Table", 'T'),
    (PaneId("preview"), "Preview", 'w'),
    (PaneId("notes"), "Notes"),
];
let table = Pane::from_definition(panes.get(PaneId("table")));
let focus_bindings = panes.bindings();
```

`pane_set!` always evaluates its checks at compile time, including in a runtime
`let`. Shortcuts are ASCII letters or digits matched case-sensitively against the title;
the first exact occurrence is bold. A displayed `T` means Shift-t, while `t` means
lowercase t. The declaration rejects absent characters, case mismatches, duplicate
keys/identities, and reserved framework Normal-mode keys or
sequence prefixes. Reservations and framework bindings share one definition.
Omitting the hotkey opts that pane out; `Pane::new` also remains available.

Add `panes.bindings()` to the host keymap, and handle `Action::FocusPane(id)` with
`Focus::focus_visible(id)`. Bindings use only Normal mode and the declared source
panes, and appear in the screen group of contextual help. Focus cannot escape a floating scope
or move to a hidden pane. Other host-generated bindings still pass through
`Keymap::new`, which rejects application-specific conflicts at runtime.

## Screen Mode and Pane Mode

The playground opens on **Screen Mode**. **Screen Mode** and **Pane Mode** are
independent sibling screens with the same Table, preview and chart.
`1 Screen Mode` and `2 Pane Mode` remain visible on nested pages. Press the number
in Normal mode or click the label to open that root screen, even when already on
one of its detail or edit screens. Only an exact root-screen match highlights the
navigation label; breadcrumbs show the ancestry of nested screens. Re-selecting
the current root is a no-op. Each root keeps its table filter, sort and selection.
All actual screen visits share one history, accessible through `:history`/`:h`.
Normal-mode `h` follows explicit parent links, independently of that history:
edit screen → record → example root. It does nothing at a root. Root navigation
does not silently restore a previously visited child screen. Floating tasks keep their
input focus; close them before navigating. Navigation stays visible but inactive
while typing or inside a floating task. `l` opens the current item.

- **Screen Mode:** `:` and `/` share a reserved row at the bottom of the screen,
  below the mode indicator. The row stays empty when neither is active.
  Commands apply to the screen; filtering still targets the table that opened it.
- **Pane Mode:** `:` and `/` replace the focused pane's bottom border line while
  active, keeping the corners and the pane's content height. Closing input restores
  the border. Commands belong to the originating pane:
  Table offers column sorting and filtering; the preview offers scrolling and editing.
  Help, Parent, pane navigation and Quit remain application keybindings.

Command completions overlay content immediately above the input. They clear their
surface before painting and do not resize the underlying table. Closing input
restores that content. Filters use only the input row. Enter keeps the filter;
Escape restores it. Each screen retains its own records, filters, marks, sort,
and table viewport. Each history entry retains its own pane focus and draft.
Editing one example does not alter the other.

The host chooses input location and presentation independently, in code.
Overrides resolve from pane to screen to app default:

```rust
use myr::{
    focus::PaneId,
    input_area::{InputConfig, InputPlacement, InputScope},
};
let inputs = InputConfig::new(
    InputPlacement::reserved(InputScope::Screen),
    [("pane-demo", InputPlacement::bottom_border())],
).with_panes([
    ("pane-demo", PaneId("preview"), InputPlacement::reserved(InputScope::Pane)),
]);
```

`InputPresentation` supports `Reserved`, `BottomBorder`, `Overlay(OverlayStyle::Bottom)`
and `Overlay(OverlayStyle::Floating)`. These policies apply to both command and filter
prompts, without runtime toggles. `BottomBorder` falls back to a reserved row for a
borderless pane or screen, which has no border to replace.

Use `InputConfig::placement_for_pane` when opening input, and `regions_for` each frame
for matching layout reservations. After rendering a bordered pane, register its outer
and content rectangles with `InputRegions::bordered_pane_content`; use `pane_content`
for borderless panes. Register a form's field IDs against its containing form pane.
`InputLine` clears and renders either prompt type. `PickerView` places completions
above the input within that pane's bounds. Native Find remains a separate floating
search example.

`Binding::command_scope` distinguishes Application, Screen and Pane commands from
where a keybinding is active. `Keymap::commands` selects by both context and command
scope; pane-specific keybindings do not automatically become pane commands.
`Binding::command("editScreen")` names a custom command separately from its
keybinding description. `Keymap::command_catalog` and `commands::Commands` produce
the same searchable picker and styled completion table for any input placement.
Names are single lowercase words or camelCase identifiers; spaces, punctuation
and conflicting names are rejected. Command names and dim descriptions use separate
columns in the shared headerless table, with no table footer. Name widths stay
stable while filtering; descriptions use the remaining space.
Search matches both the name and description, with exact names ranked first.
For example, `:column` finds `sort`, while `:editScreen` selects that exact command.

`button::Button` renders an exact-case bold hotkey and registers its hit area as
`Kind::Button`. Hosts dispatch Enter and clicks through their normal action handler.
`Form::with_submit` includes a button in field navigation and reserves its row when
fields scroll. After persistence succeeds, `Form::mark_saved` or `Editor::mark_saved`
establishes the new clean baseline without replacing the draft or moving focus.

`screen_navigation::ScreenNavigation` uses one declaration for numbered labels,
keybindings and click targets. `KeymapOptions::counted_motions` is an app-level
configuration choice, disabled by default and in this demo. Enabling it restores
Vim-style counts and rejects unmodified numeric hotkeys in Normal/Visual mode,
including numeric `pane_set!` shortcuts. Applications choose this at construction;
there is no runtime toggle.

```rust
use myr::keys::{Keymap, KeymapOptions};
let keys = Keymap::with_options(Keymap::standard(), KeymapOptions {
    counted_motions: true,
}).unwrap();
```

## Editing examples

Set `EDITOR` before launching, for example:

```sh
EDITOR=nvim just ui-playground
```

The same widgets are used in both layouts: Name and Pages text inputs, a multiline
Description textarea, a Type select, and a Save button. In Normal mode, `j/k` or
arrows move between controls; `Tab` cycles them. `i` or `Enter` edits a focused input;
`Enter` on the button saves.

- Text inputs: type normally; `Enter` finishes the field.
- `Option-Delete` / `Alt-Backspace`, `Ctrl-Backspace`, and `Ctrl-w` remove the
  previous whitespace-delimited word, including trailing whitespace, in filters,
  command inputs, text fields and textareas. Text after the caret stays intact.
  Option must be sent by the terminal as Alt/Meta; both ESC+DEL and ESC+Ctrl-H
  Backspace encodings are supported.
- Textarea: `Enter` inserts a newline; arrows move the caret through wrapped
  lines. Multiline paste preserves line breaks. `Esc` finishes the field.
- Select: `j/k` or arrows move through choices; `Enter` confirms. `Esc` or moving
  to another field cancels the pending choice.

`s`, clicking Save, or `:w` validates and saves without closing. `:wq` saves and
closes only if validation succeeds. Try an empty name or a non-numeric page count
to see validation. Saved values become the baseline for subsequent edits and
cancellation. All changes stay in memory in this demo.

The external-editor widget previews a JSON5 draft. `e` hands the terminal to
`$EDITOR` (falling back to `$VISUAL`); save and close that editor to return to the
same pane. The external editor itself uses the terminal or its own window, rather
than being embedded inside a Ratatui pane. Editor arguments are supported, including
quoted paths and `code --wait`; commands are not run through a shell.

Returning from the editor never applies the draft. Invalid JSON5, invalid values
and failed editor exits preserve the draft for correction. Press `e` to retry,
then `s` to validate and apply it to the synthetic record. Parent navigation protects unsaved
changes; Normal Escape closes floating editors with the same guard and stays on
full-screen editors. Floating editors close to their originating pane; closing
full-screen editors visits their record parent. Full-screen forms participate in
screen history.

The editor uses a private temporary directory (0700) and file (0600 on Unix),
reads up to 64 KiB, and removes the draft on save/discard or normal shutdown.
A forced process kill can leave a temporary draft.

Pane footers use `pane::Footer`. Attach one with `Pane::footer(...)`; the pane
returns a body rectangle that excludes the footer's wrapped height. Footer content
stays at the bottom when the pane resizes or its body grows. Styled lines are
preserved, and long text wraps within the pane.

First register the pane with `InputRegions::bordered_pane_content` (or `pane_content`
without borders), then call `Footer::render` on the returned area. The footer sits
above any reserved input row, or immediately above the border when input overlays it.
Render the body only in the rectangle returned by the footer. Forms, external-editor
previews and pickers share this component.

Table totals can occupy multiple rows with `Table::with_footer_rows`. Each row
has one styled cell per column; all totals use the body's column widths and
alignment, sit below a single rule, and remain outside scrolling and selection.
Use separate rows for values that cannot be combined, such as different currencies.

## Table sorting

Each sortable column offers ascending and descending ordering through the shared table API,
including columns temporarily hidden by a narrow layout. The demo uses `s` to open
a compact, single-pane option list on the Table and related-record List. It starts
in Normal mode with the current sort highlighted. `j/k` or arrows move; Enter or
`l` applies the choice; `h` or Escape cancels. `/` filters the list using the configured
screen or pane input line, without a separate search or preview pane. Enter keeps
the filter and returns to list navigation; a second Enter chooses the option.
Escape while filtering restores the prior query and cursor. The active table
column/direction appears beside its filter; cancelling leaves the order intact. Sort choices persist through filtering and history navigation. The
former `gt Group` toggle was only type ordering and has been replaced by Type sort.

Register `table::sort_binding(pane_id)` in the host keymap, handle `Action::Sort`
by presenting `Table::sort_choices()`, then call `Table::sort(&mut rows, choice.sort)`.
`picker_view::ChoiceListView` combines `Picker` state with a host-supplied `Table`,
plus the shared pane, focus, scroll marker and input layout. Use
`Table::without_header()` and no footer for a column-aligned option list.
`Column::content` sizes left-aligned cells to their contents; hidden headers do not
affect those widths. Sort choices use separate column-name, arrow and direction
cells; filtering does not change their alignment. It works in either a screen pane or a
floating pane; the host supplies placement and the usual filter/accept actions.
This is an optional composition. Hosts can use the underlying pane, row state,
matching, input and rendering pieces directly to build different layouts.
Keep the chosen `Sort` in screen state and reapply it after changing visible rows.
Use `table.sort(&mut rows, None)` to apply the declared default and
`table.sort_label(None)` for its column/direction label. Passing a chosen `Sort`
(or `Some(sort)`) uses that override instead. `default_sort()` exposes the declaration
when initializing retained screen state. Apply ordering when rows change, never on
cursor movement or each render. A new table or grouping starts at its first sorted
row; filtering and refresh preserve the user's current row and sort.
Sorting preserves the current record, persistent marks, filtered membership and
footer totals. Equal values retain their previous relative order. Fuzzy search
and command pickers retain relevance order rather than opening a nested sort task.

Columns declare display formatting and sorting together. `Column::text`,
`Column::content`, and `Column::value` return a builder that must end with
`.sort_by(...)` or `.unsortable()` before it can be passed to `Table::new`.
Exactly one sortable column must also declare `.default_sort(Direction::Ascending)`
or `Descending`. `Table::new` rejects missing defaults, multiple defaults and a
default on an unsortable column, including when there are no rows. Fully unsortable
tables keep their supplied order and have no default or sort control.
There is no implicit sorting of rendered text and no positional sort-key override.

```rust
use myr::table::{Column, Direction, Table};
struct Record { name: String, amount_in_cents: i128 }
let records = vec![(42, Record { name: "Example".into(), amount_in_cents: 125 })];
let table = Table::new(vec![
    Column::text("Name", |r: &Record| r.name.clone().into())
        .sort_by(|r| r.name.to_lowercase()).default_sort(Direction::Ascending),
    Column::value("Amount", |r: &Record| format!("{} cents", r.amount_in_cents).into())
        .sort_by(|r| r.amount_in_cents),
    Column::content("Action", |_: &Record| "Open".into()).unsortable(),
], records, None).unwrap();
assert_eq!(table.sort_choices().len(), 4);
```

The host supplies raw `Ord` keys: exact decimals for money, dates or normalized
ISO dates for chronology, and the underlying numeric value for a chart bar.
Text collation and missing-value ordering are explicit host choices. Disabled
columns never appear in `sort_choices`; direct attempts to sort them return an
error without changing the selection. This policy also holds for empty tables.

Formatters and keys are evaluated once per row when constructing the table.
The table caches styled cells and ranks; it retains neither host records nor
closures. Keys are never parsed from currency strings or converted to floating
point. Any ordered key type works. Sorting changes
only the visible ID order; cursor movement renders cached cells without sorting.

## Scrolling

Overflowing tables, lists, text viewers, help, editor previews and textareas share
`scroll::ScrollState` and a right-edge scroll marker. The thumb shows the visible
portion and its position. It disappears when all content fits, including after
filtering or resizing. The marker has its own gutter so it cannot overlap text,
numeric columns or the focused row background; pane footers stay fixed.

`wheel_delta` translates unmodified vertical terminal wheel events (including
trackpads) into bounded scrolling. Hosts hit-test the pointer through
`Focus::target_at`, then scroll the target without changing focus. Floating scopes
block events from reaching the screen behind them. `Rows::scroll` keeps the row
cursor visible and preserves marks; textarea scrolling leaves the caret and draft
unchanged until editing resumes. `Form::scroll_at` lets nested controls scroll
first, then scrolls the form when more fields are outside the viewport. Form
navigation reveals hidden fields; `Form::cycle_field` includes them for Tab cycling.

Use `ScrollState::render_text` for wrapped text, or use `ScrollMetrics::content_area`
and `render` around custom content. Content and viewport measurements determine
the marker. The marker
is an indicator, not a draggable control.

## Library boundary

| Module | Responsibility |
| --- | --- |
| `focus` | Pane identity, mode capabilities, geometric focus, floating focus scopes and restoration |
| `keys` | Validated key registry, counted motions, sequences, contextual actions and delayed hints |
| `screen` | Typed routes, registered screen definitions, parameter resolution/completion, state construction and guarded screen history |
| `request` | Pane resource state/timing, refresh targets, request identity and stale-result rejection; no I/O runtime |
| `loading` | Stateless compact spinner, elapsed time and failure status; optional pane-title composition |
| `interaction` | Optional command menus/dialogs, history choices and filter-session snapshots |
| `choice` | Optional filterable single-list dialog with accept/close results |
| `navigation` | Low-level generic history used by the screen router |
| `screen_navigation` | Persistent screen labels, shortcut bindings and click targets |
| `scroll` | Bounded viewport state, wrapped text, vertical wheel events and shared overflow markers |
| `selection` | Stable IDs, current row, persistent marks, transient visual ranges and viewport |
| `form` | Text, textarea and select fields, dirty tracking, focus targets and rendering |
| `editor` | Private external-editor draft, safe argument parsing, retry state and preview |
| `input` | Grapheme-aware editing, paste sanitization and horizontal text scrolling |
| `input_area` | Shared command/filter placement, reserved/border rows, overlay surfaces and compiled app/screen/pane policies |
| `picker_view` | Simple option lists and search/preview pickers with shared input placement |
| `picker` | Native fuzzy result state with independent prompt, current result and marks |
| `pane_hotkeys` | Compile-time pane title/shortcut declarations and scoped focus bindings |
| `pane` | Optional border/title/controls, bottom-anchored footers, overlay placement, input and compact key hints |
| `help` | Contextual binding snapshot, task groups, fuzzy filtering and wrapped text scrolling |
| `table` | Cached formatted rows, responsive column sizing, viewport-only rendering and totals |
| `theme` | Semantic roles, named ANSI colours, shared focused/marked styling |
| `terminal` | Terminal lifetime, event batching, redraw-on-change, signal/panic cleanup |

Applications implement `terminal::Application`, arrange panes with Ratatui,
and route `Dispatch` outcomes to their own state. `Application::capture_mouse`
opts into click and wheel reports (without drag tracking) at startup; the default is disabled. The
playground enables it unless `--no-mouse` is passed. Terminal cleanup disables
reporting on exit, including signal and panic paths. `BindingGroup` supplies task categories for standard actions; hosts assign their
custom actions with `Binding::group`, including custom group names. Help sorts by
category and then description, independent of registration order. `Keymap` supplies descriptions
for both contextual help and pending-prefix hints. Pane Mode's command picker
selects active pane commands; Screen Mode uses a screen-wide catalog. User text
reaches `TextInput` in text modes.
Normal-mode actions cannot fire while typing: `p` remains text in input modes.
`Ctrl-w` retains its text-editing word-delete behaviour. Leave Insert first to
enter Pane mode with `p`. Pane mode persists across focus changes.
`p`/Enter/Escape leaves it without opening a record, navigating
history, closing a floating task or discarding a draft. In Normal mode, `h` visits the logical
parent and `l` is Open / accept.
Pending multi-key sequences such as `g` still show delayed which-key hints.

`Kind::Rows` supports marking and visual ranges; `Kind::List` supports single
selection, as used by the command picker. Input and preview panes expose different
modes. Only focusable panes enter a `Focus` scope. Charts and passive previews need not
be focus targets. Clear current-scope geometry with `Focus::clear_areas` before
rendering, then register visible panes using `set_area`. Directional navigation
prefers overlapping neighbours, then distance, then top-edge alignment for horizontal
moves or left-edge alignment for vertical moves. Cycling skips hidden panes.
`Focus::ensure_visible` restores focus when resizing hides the current pane.

In the wide playground layout, `p`, `l`, `j` reaches the chart from Table via
Text preview. From the chart, `h` goes to Table and `k` goes to Text preview.
From Table, `l` chooses the top-aligned preview. The chart also supports click
and Tab focus. `Kind::Display` allows focus and pane navigation without row,
filter, editing or Open actions.
`Focus::target_at` hit-tests only the current scope, including borders.
`Table::render` registers visible body rows on `Rows`; `Rows::row_at(position)`
returns their stable IDs after filtering, sorting and scrolling. Headers, rules,
footers, empty space and scrollbars never identify a record. Changes to visible
IDs invalidate old hit areas; each render refreshes them, including narrow/empty
layouts. Within the active focus scope, hosts select the clicked ID and dispatch
the same action as Enter for enterable rows. Non-enterable content only receives
focus. `activation::DelayedActivation<T>` supports a configurable, non-blocking
delay: schedule a target, cancel it on intervening input, then consume it from
`Application::tick` only if the originating pane and row are still current.
The playground uses 200 ms for row clicks. Mouse handling is controlled by the
application-wide `capture_mouse` setting; the playground's `--no-mouse` disables
clicks and wheel input throughout the app. The host
handles focus changes and associated input/selection transitions. In the example,
clicking another pane accepts an active filter, cancels an uncommitted visual range,
and preserves editor drafts. Clicking the same pane’s chrome retains its input
mode; activating a row accepts the current filter and leaves input mode before
dispatching its action.
A floating task pushes its own scope and pops it when closed;
passive hints never take focus. Pane placement, visual chrome and focus are
independent. `screen::Router<Route, State>` retains application-owned screen states
without cloning them, using `navigation::History` internally. Catalogs load
parameterized routes and derive titles from their models; load errors do not
change history. Applications supply route identities and breadcrumb ancestry;
visit history and breadcrumb ancestry are separate concepts. Floating tasks stay
outside screen history. The host guards dirty drafts before closing a task or
navigating away.

`Rows::action_targets` resolves marks and visual ranges before the cursor. The
host decides whether an action supports that many records. `form::bindings`
provides field-scoped Normal-mode motions; `Form::adjacent_field` follows field
order independently of pane placement.


`FormSession` includes a local command picker with `:w` and `:wq` by default.
It emits `Action::Save` or `Action::SaveClose`; the host owns validation, persistence,
and closing after success. Use `mode()` for the form's current mode, including
command input. Hosts composing their own command UI can use `with_host_commands()`
and include the same defaults from `form::commands()` in their catalog.


`Rows::set_visible` preserves marks by identity, including hidden marks. A visual
range is cancelled when visibility/order changes. Use `retain_marks` when records
are actually deleted. `Table` precomputes formatted data/widths on construction;
rebuild it only when source data, view totals or theme changes. Cursor movement
must not query persistence or reformat every record.

The host owns data, filtering/grouping meaning, validation, drafts, saving,
routes and asynchronous work. The framework owns generic form inputs, temporary
text drafts and terminal handoff. JSON5 serialization, record validation, save and
discard are playground host code. `Application::take_terminal_command` supplies
an editor command; the runner restores cooked terminal mode before starting it,
resumes the TUI and invokes `terminal_command_finished` on completion or failure.
Hosts must use a waiting editor command and explicitly decide whether to save.
`request::Resource<T>` and `RequestSlot<T>` track result relevance without choosing
an I/O runtime. See the background example and architecture document for pane
ownership, cancellation and revision handling. A loadable pane can render:

```rust,ignore
let mut pane = Pane::new("Records").focused(focused);
if let Some(status) = LoadStatus::for_resource(&data) {
    pane = pane.title_right(status.line(now, theme));
}
let body = pane.render(frame, area, theme);
```

The host requests redraws at `LoadingIndicator::INTERVAL` while loading.
`LoadStatus` includes the static failure state; hosts wanting activity only can use
`LoadingIndicator::for_resource`, omitting elapsed seconds with `.elapsed(false)`.
`Resource::last_loaded_at()` is optional metadata for host-defined controls/footer content, not an automatic
success badge or guarantee of source freshness. `Command::refresh` supplies the
canonical command and alias for `RefreshTarget::Pane(id)` or `RefreshTarget::Screen`.
Register it only when the target supports reloads; dispatch reads in application
code. No worker runtime or model-specific refresh logic lives in the framework.

There is no application plugin system, database integration or public API
stability promise yet.

## Verification

`just check` checks formatting and lint, verifies compilation without
optional features, runs Rust tests once with all features, and
exercises the real-terminal example at 80/120 columns and in monochrome, including
10,000 records. Navigation workflows also check filters and marks after parent navigation,
related-record visits, floating screens, forward-branch replacement and dirty-draft
guards. Command checks exercise both compiled screen styles, pane-scoped actions,
one-press cancellation and draft/selection preservation. Editor workflows run a synthetic editor process to verify cooked terminal
mode, both placements, invalid JSON5, validation, retry, explicit save/discard,
missing executable handling and temporary-file cleanup. Pane checks cover keyboard and mouse focus, floating scope boundaries,
text modes, filters/drafts, ignored gestures and restoration of mouse reporting.
The PTY simulates reported clicks; native Shift-drag selection is handled by the
terminal emulator and requires manual checking there. The check builds only the
examples and this library. The
background terminal workflow covers animated title status, screen/pane refresh,
completion cleanup, independent reads, cancellation, stale replies, failed
loads/saves, duplicate save suppression, history restoration and
optimistic revision conflicts at both widths. Captures are optional and must stay
outside Git:

```sh
just test-ui-playground --list
just test-ui-playground --workflow editor --width 80 --width 120 \
  --artifacts /private/tmp/myr-framework-qa
just test-ui-background --workflow live-logs --color plain
```

Omitting selectors runs each suite's full matrix. `--list` does not build or run
fixtures, even through Just. Unknown names and empty selections fail. The shared
transport/selector lives in `test_support`; it never imports a suite. See the
[validation guide](../../../docs/testing.md) for test-layer ownership and timing options.

The Python terminal harness uses the Nix development environment's existing
`pyte`/Pillow packages. No system packages are installed. See Ratatui's
[popup rendering](https://ratatui.rs/recipes/render/overwrite-regions/) and
[testing guidance](https://ratatui.rs/recipes/testing/snapshots/) for the underlying
rendering/test model; the interaction invariants and PTY checks are project-owned.

## Optional JSON5 highlighting

Enable `features = ["json5"]` on the framework dependency to use
`json5::highlight(source, theme)`. The feature is off by default and adds no
third-party dependencies. It returns ordinary Ratatui lines for a paragraph or
`ScrollState::render_text`, in either a fixed or floating pane.

Keys, strings, numbers and literals use semantic theme roles; comments and
punctuation are dim. JSON is supported as a subset. The tolerant lexer preserves
source text, including comments, escapes and incomplete drafts; it does not
validate or reformat. Cache the styled lines until source or theme changes.
Monochrome retains bold keys/literals and dim comments without syntax colors.

## Diagnostic viewer

`logs::LogView` accepts presentation data, without requiring a logging library,
filesystem storage or host models:

```rust
use myr::{logs::{LogEntry, LogView}, pane::Pane, theme::Theme};
# use myr::ratatui::{Frame, layout::Rect};
# fn example(frame: &mut Frame, area: Rect, theme: Theme) {
let mut view = LogView::new(vec![LogEntry {
    id: "load-1".into(),
    timestamp: "2026-01-02T12:00:00Z".into(),
    operation: "records.load".into(),
    message: "Service unavailable".into(),
    ..LogEntry::default()
}]).with_source("Session diagnostics");
let body = Pane::new("Logs").focused(true).controls(view.controls(theme))
    .render(frame, area, theme);
view.render(frame, body, theme);
# }
```

Retain the view between frames to preserve scrolling. Register `logs::bindings`
for its preview pane, dispatch movement actions through `view.action`, and wheel
scrolling through `view.scroll`. Hosts decide how to close it, whether to show
it as a floating pane, when to supply updates, and where diagnostics live.
Call `view.update(entries, storage_error)` on the event loop with a new snapshot;
it returns whether anything changed. Give every entry a stable, unique `id`. The
view preserves the current filter, active input/caret and the wrapped entry line
being read. At offset zero, new entries stay visible. If retention removes the
anchored entry, the old offset is clamped to the available content. Empty IDs
preserve only numeric offsets. Passing `None` clears an earlier storage warning.
Escape from a filter edit restores its original anchored viewport even if entries
arrived while typing. Both runnable hosts update open log panes automatically.
`/` starts a live, case-insensitive fuzzy filter over each entry's operation and
message. Matching entries retain all their details and original order. Enter keeps
the query; Escape restores the previous query and scroll position. An empty query
shows everything. Source and storage warnings remain visible even with no matches.
Use `view.mode()` in the active key context, route text/paste to `view.text` and
`view.paste`, and dispatch Filter/Accept/Escape through `view.action`. Close the
view on Escape/Parent only in Normal mode. `view.controls(theme)` supplies the
filter label; `view.filter_input()` exposes the active input for host placement
(e.g. `InputLine::render_on_border`). The two runnable hosts use bottom-border
inputs that preserve the pane corners.

`with_error` displays a storage/collection error alongside retained entries.
`lines` exposes the styled content for other compositions. Entries keep their
supplied order; timestamps are host-formatted strings. No I/O or new dependencies
are required by the viewer. See `examples/background` for an executable consumer.
