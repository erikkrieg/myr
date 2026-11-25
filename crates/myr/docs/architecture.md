# Framework architecture

`myr` is a domain-independent library. It must remain usable by
a wide variety of applications. The playground is a synthetic consumer of its
public components, not a separate implementation of the interaction model.

## Screens, routes and loaded state

| Concept | Framework API | Responsibility |
| --- | --- | --- |
| Screen definition | `screen::ScreenDefinition`, `ScreenId` | One reusable screen template, with a unique identity, destination name, description and parameter labels |
| Concrete route | Application type implementing `screen::Route` | Identifies one destination, including all required model IDs and context |
| Screen instance | `screen::Screen<Route, State>` | An immutable route identity paired with application-owned presentation state |
| Catalog | `screen::ScreenCatalog` | Registers definitions; declares parents, validates destination expressions; constructs presentation state and supplies model-derived titles and completion results |
| Router | `screen::Router` | Validates/constructs destinations before changing history; protects retained state and handles visit navigation |
| Navigation link | `screen_navigation::ScreenLink<Route>` | A shortcut to a concrete route, optionally rendered in a header or footer |
| Pane | `pane::Pane`, `Focus` | A layout region hosting a widget, with borders, titles, controls, footer and focus |
| Widget | `Widget`, optional `derive` | Presentation behavior, interaction state, typed settings and messages to its host |

Definitions are finite; their instances need not be. A record details definition
can load record 18 or record 19. Those are distinct routes with the same template.
Titles may be identical or change after an edit without changing either route.
Use stable IDs, never display names or row indexes in a filtered table, for model
identity. Resolve relative context when constructing the route and keep it there.
The playground includes the owning example in record routes because each example
has independent records, even when their numeric IDs match.

The catalog's synchronous `load` constructs presentation state and validates the
destination. It must not block the event loop on I/O. Cached application data can
seed that state; otherwise a pane starts with an empty resource and loads after
navigation. The router owns no data requests, worker, database or persistence. History retains cursor positions, pane focus,
filters, scrolling and drafts. Shared application models stay outside history.
Cached projections in view state can be refreshed explicitly via `screens_mut`.
Refresh only instances belonging to the relevant model context. Hosts may also
choose persistent per-destination presentation state: the playground deliberately
reuses each root table's filter, marks and viewport across visits. Record panes
and form drafts belong to individual history entries.

## Navigation and history

Every new screen visit goes through the same `Router::goto` path: table Enter,
delayed row clicks, navigation links, parent navigation and `goto` completion. Text destinations can
also use `Router::goto_input`. Resolving/loading must succeed before adding a
history entry or discarding a forward branch. A failed destination leaves the
current route, state and history unchanged. Reopening the exact current route is
a no-op and does not reload it or erase an unsaved draft.

Back and Forward restore existing loaded screen state rather than loading a new
copy. A successful visit after Back replaces the forward branch. Hosts opt into
`Router::protect_history_with` to identify dirty drafts or dispatched saves. New
visits that would discard any protected forward entry fail without changing
history. Leaving a protected current screen is allowed because it remains in
history. `jump`, Back and Forward retain all entries. Hosts still own explicit
discard/quit policy; the router never persists or saves a draft. The playground retains a full-screen form in
history when navigating away, restores it through the history picker, and uses its existing discard
confirmation when explicitly closing an edited form.

`Router::history` exposes retained visits in chronological order with opaque,
session-local `HistoryEntryId`s and a current-entry flag. A visit ID identifies
one history entry, not a route: repeated visits to the same route can retain
different drafts. IDs are never reused within a router after branch replacement.
`Router::jump` restores that visit without loading it, adding a visit or clearing
the forward branch. Stale IDs and the current ID are no-ops. History IDs are not
durable bookmarks; use routes for destinations outside the current session.

The playground's `history` command (`h` alias) opens a focused floating choice
list, newest visit first. It labels the current visit and includes route context
so parameterized screens from different roots remain distinguishable. Filtering,
scrolling and row activation use the usual list components. Opening, filtering
and cancelling the picker do not change screen history.

Navigation links are destinations, not containers for child screens. They compare
the full current route, including parameters. A record screen must not select the
tab of an ancestor merely because its breadcrumbs or input configuration refer
to that ancestor. Re-selecting a root's shortcut from a nested screen opens the
root. Navigation can appear in a header, footer or another host-chosen area;
`ScreenNavigation::render` receives its rectangle and does not impose placement.

`ScreenCatalog::parent` declares a logical parent route, or `None` for a root.
`Router::ancestry` supplies root-to-current routes for breadcrumbs, rejecting
cycles and unregistered parent definitions. Normal-mode `h` invokes
`Router::go_parent`, which visits that parent through `goto`; it never chooses
the previously visited screen. It works when the parent has never been visited.
At a root it is a no-op. Missing parent data leaves the current state/history
unchanged. Hosts derive breadcrumb titles from the same parent routes.

In the playground, records belong to their example root; related records are
siblings. Form and external-editor screens belong to the record they edit.
Closing a full-screen editor (including `:wq`) visits that parent. Dirty drafts
still receive the existing discard guard. Floating tasks close to the underlying
pane before any parent navigation. `l`/Enter remains activation; in Pane mode,
`h`/`l` still move pane focus spatially.

History is a separate dimension. Router Back/Forward APIs and `jump` traverse
retained visits; the playground exposes them through `:history`/`:h`. Those
commands do not determine parent links. Parent navigation creates a new visit,
while a history jump restores an existing one without adding a visit.

## Panes and composition

`Widget` is the interactive content contract: rendering, input/action handling,
keybinding discovery, typed settings and messages to the host. Implement it directly
for custom behavior, or enable `derive` and use `#[derive(Widget)]` with one
`#[widget]` delegate field. Derivation forwards behavior; it does not invent rendering,
persistence or application policy. Settings changes preserve local interaction state.

`Pane::with_widget` hosts owned or borrowed widget content; `Pane::draw` reserves
borders, controls and footer space before rendering the widget. `Pane::event`
delivers events only when focused. Screen-level focus/hit testing still selects the
recipient; widgets emit typed messages for host navigation and I/O. `Table::view`
implements this same contract with independent retained row state. `TextView`
uses retained scroll state and optional wrapping settings; `FormSession` emits
save actions to its host, and `Editor` provides external-editor preview content.
These widgets share action motions without performing application persistence.
Hosts can compose these adapters with their own filters and actions. Domain
models and worker dispatch remain application-owned.
The lower-level
`Pane::render` remains available for custom compositions that need the content rect.

A screen can compose any number of panes. Each pane can contain arbitrary
application-specific widgets or framework components such as tables, lists, forms,
previews, charts, inputs and buttons. The same components may occupy fixed layout
regions or floating regions. Widgets do not own routes or assume a particular pane
layout. Convenience compositions such as pickers are optional.
Retained command dialogs can update their command catalog with `update_commands`;
the query and surviving selected action are preserved as available actions change.

The application owns the settings contract exposed by each pane in `.myr`
files: setting names, types, defaults, validation and how values affect its widgets.
A widget's capabilities do not automatically become user-configurable settings.
For example, an application can use the framework table with fixed columns, expose
column selection through a table adapter, or expose its own domain-specific settings.
The presence of a table does not require column or sort-picker configuration.

The framework parses arbitrary widget settings into a JSON5 value tree, merges
layers and retains per-value provenance. `PaneSpec::widget` registers the settings
contract. `WidgetSettings` decodes and validates the final merged object before
publication; `ResolvedWidgetSettings` retains both its typed value and source tree.
`title`, `border` and `floating` are pane appearance settings; other top-level pane options are
widget-owned. Table projection/sort options live in the opt-in table adapter,
not in the layout resolver. Validation failures leave the last good configuration
and retained widget state intact. JSON5 values, including null and non-finite
numbers, remain available to application decoders.

Configuration and Rust are complementary ways to compose the same primitives.
Applications may combine configured regions with interactions constructed in Rust,
including behavior the current configuration language cannot describe. Both paths
share the framework's focus, input, styling, navigation and state ownership rules.

Real integrations should expose omissions in the original layout plan. Extend the
framework with reusable capabilities or compositions when those cases arise, and
add declarative support where it has a useful, stable meaning. Keep domain logic
and app-specific interaction choices in the host. Record a configuration gap when
an application wants to expose a setting but the framework cannot support it;
absence of configuration for an available widget feature is not itself a gap.

Every pane created by a host belongs in its catalog, including help, logs,
commands and other utility panes. Transient invocation is lifecycle, not a separate
kind of layout entity. A registered pane can be placed in any screen grid or use
its floating defaults; invocation focuses an existing fixed instance. Widget
settings apply in either location. The host supplies context when available and
shows an empty state until then, without rejecting the pane's placement. Utilities
must not rely on being fullscreen, modal, or the only active pane.

Declare pane title mnemonics with `pane_set!`; use the same definitions for
`Pane::from_definition` and active keybindings/help. `PaneSet::definitions()`
lets a host compose differently sized screen layouts through a common slice;
`pane_hotkeys::bindings` builds focus bindings from that slice. Compile-time
checks cover title characters and reserved framework keys; the composed `Keymap`
also validates collisions with available application actions. Transient input
and floating scopes must not inherit background pane shortcuts.

For embedded application layouts, a host can validate its registered mnemonic
against the compiled document when initializing its pane definitions. Runtime
user titles use `Pane::with_title` to retain that exact key without allocating
permanent strings. Validate any host naming rules before publishing overrides;
keep route/model identity and action bindings independent of displayed titles.

Changing pane focus or opening a floating pane within the current screen does
not add screen history. Floating interactions push a focus scope and restore the
underlying scope on close. Click hit testing stays within the active scope.
The playground's floating record preview is a pane; opening its full details
invokes the corresponding record route. Apps decide whether a task is an in-screen
pane or a distinct screen and must use that choice consistently.

Input placement, counted motions, click navigation, focus styling and pane
hotkeys remain independent policies. A route does not encode transient focus or
typing mode. The playground carries its input-style context in its route so that
History restoration uses the appropriate Screen Mode or Pane Mode policy.

## Pane resources and background work

A pane owns the loading state for its widget. A screen with several data panes
can load, refresh, fail and retry them independently. `request::Resource<T>` is
optional state held alongside the pane's other presentation state; `Pane` itself
remains layout/chrome and never performs I/O. A pane can own multiple resources.

The application submits work and returns typed results through its event loop.
`Resource::begin` issues an opaque request ID; `complete` accepts only the current
request. Superseded, cancelled, duplicate and another pane's results do nothing.
Refresh keeps the previous value visible; a failure adds an error without erasing
that value. `replace` applies a newer saved model and invalidates older reads.
Rendering loading/error/retry UI remains the host's choice.

`terminal::capture_background_unwind` isolates handled worker panics from terminal
restoration and stderr output, including libraries that catch their own panics.
It returns the result and up to four bounded panic diagnostics (message, location,
and backtrace), including panics caught inside libraries. Hosts own private logging.
It is thread-scoped; unrelated/foreground panics retain the normal hook. Hosts
route failures by request/visit/pane and discard worker state after an unexpected
panic. This is not transaction rollback or capture of arbitrary stdout/stderr;
background code must still return errors and configure subprocess streams explicitly.

`Resource::loading_since` is monotonic animation timing; `last_loaded_at` records
when the current successful read completed, not the age of the source data.
Failed or cancelled refreshes retain that timestamp with the previous value;
stale results cannot change it. `replace` clears it because applying a saved model
is not a successful read. The explicit `begin_at`/`complete_at` variants allow
clock-independent tests.

`loading::LoadingIndicator` is an optional, stateless composition for a resource's
pending state. Pass its line to `Pane::title_right` for right-aligned title status.
The pane clips left/right titles without overlap; widgets keep their content area.
Hosts schedule animation redraws while pending, using the indicator's interval.
After completion, failure or cancellation, `for_resource` returns `None`; there
is no persistent Loaded badge. Hosts may use resource metadata in their own pane
controls/footer when a last-loaded timestamp or persistent status is useful.
`loading::LoadStatus` composes the activity indicator with a static failure status.
It reads the same resource; it adds no request state or I/O. Errors remain visible
until retry clears them, while idle/cancelled/success states produce no title.
Error details and retained data remain host-composed pane content.

`Command::refresh(RefreshTarget)` registers `refresh` with alias `r`, carrying either
a concrete pane ID or a screen target. It is opt-in, not part of the standard keymap.
Pane commands capture the focused pane when the command interaction opens; screen
commands request all loadable panes on that screen. Hosts dispatch actual reads,
validate availability and omit refresh from forms and panes without loadable data.
Refresh neither navigates nor saves. An ordinary binding can use `Action::Refresh`
to expose the same command through a keymap-generated catalog.

Cancellation invalidates interest in a read. It does not terminate a thread or
roll back a write. The background example invalidates a departing screen's reads,
then retries on a history revisit. Other hosts can retain background reads when
that is useful. Completion must never navigate the router implicitly.

Writes have a different lifetime: the example's `RequestSlot<HistoryEntryId>`
associates a dispatched save with its originating draft, even after navigation.
It disables edits to that draft until completion, rejects duplicate dispatch,
preserves the draft on failure, and protects the visit from branch replacement.
Successful writes refresh clean views of that model; dirty drafts retain their
base revision. Application/service revision checks reject conflicting saves.
Request IDs establish relevance, not data freshness or transactional correctness.

`examples/background` is a second, synthetic consumer with two independently
loading panes, delayed replies, retry, failed saves and revision conflicts. Its
worker uses channels and owns an in-memory store. Its `record <id>` template uses
pane-scoped refresh; `screenRecord <id>` demonstrates screen-scoped refresh.
These are compiled screen policies, not a runtime preference switch.
The framework imposes no async runtime, thread pool, channel or persistence
implementation.

## Optional interaction compositions

`interaction::CommandMenu` builds command/destination choices and headerless
columns; the playground composes it with its own screen/pane input placements.
`help::HelpPane`, `logs::LogPane`, `history::HistoryPane` and
`interaction::CommandDialog` are framework-provided panes.
Their `spec(name, id)` constructors register framework defaults and settings contracts;
applications can override those defaults in their embedded `.myr`, and users can
apply presentation overrides through the normal layers. All can occupy fixed or
floating layout regions. `pane::Presentation` supplies host geometry, border focus,
input focus and theme to their configured `draw` methods.

Help content remains application logic. Hosts construct `Help` from the bindings,
availability checks and context groups they choose, then supply it to `HelpPane`.
The framework owns filtering, input cancellation, scrolling, styling and rendering.
`HelpPane::update` replaces the supplied content while retaining the filter and
viewport. Layout configuration does not define help sections, bindings, action
availability or callbacks. Likewise, hosts supply `Commands` and a `ScreenCatalog`;
the command pane owns matching, completion selection, input and presentation.
`CommandDialog::view` implements `Widget` by borrowing that catalog for events,
returning actions or destinations for the host to execute. It never owns a model.

`HelpSettings`, `LogSettings` and `HistorySettings` expose filter enablement, input
scope and input presentation; `CommandSettings` exposes input presentation. All use
ordinary pane titles, borders and floating placement. These compositions have
framework settings contracts; custom application widgets may still define their own JSON5 settings.

The command dialog accepts Up/Down and Ctrl-k/Ctrl-j to move through completions
without changing the input. Enter activates; Tab completes the selected entry.
Moving the text cursor or pressing an unhandled key preserves the selected result.

`history::HistoryPane<Id>` accepts application-supplied `HistoryEntry<Id>` snapshots:
stable visit IDs, titles, context and a current-visit flag. It preserves application
order and initially selects the current visit. The pane owns the headerless table,
filter input, scrolling, selection, mouse focus and layout settings. Its `Widget`
events return `HistoryResult::Jump(id)` or `Close`; the host performs navigation.
The component does not require a router. A host can supply newest-first
entries and handle jumps with `Router::jump`, preserving retained screen state
without creating another history visit.

`HistoryPane::update` refreshes labels and current markers as well as the entry
list, retaining the query and surviving selected identity. Filter cancellation
restores its saved selection against the latest entries, so removed visits cannot
reappear as stale jump targets. Duplicate identities are rejected before changing
state. Mouse clicks focus a row; hosts may use `focus_at` and `selected` with their
delayed activation policy. User settings control presentation, not visit contents,
history retention or navigation policy.

`history_choices` remains a convenience for hosts composing their own history UI
from a router; it uses the same history columns. `choice::ChoiceDialog` is a
filterable single-list composition with normal/filter modes and accept/close
results. Its `update` preserves interaction state when replacing choices.
`FilterSession<S>` snapshots a query and selection or scroll state for Escape
restoration. None of these helpers saves models or chooses routes.

`logs::LogPane` is an optional diagnostic pane implementing `Widget`. Applications
supply `LogEntry` snapshots in their chosen order, plus optional source labels and
collection errors. The framework supplies the pane frame, input placement, semantic
styling, escaping of terminal control characters, wrapped scrolling, overflow
markers and keyboard/mouse interaction. Filtering matches operation/message, keeps
complete entries in host order, and restores query/viewport on cancellation.
`LogPane::bindings` supplies scoped bindings; hosts route events using the pane's
current mode and handle its close message. Application `.myr` defaults and user
overrides control presentation. They do not define entries or collection policy.
Changing settings preserves interaction state: disabling filtering prevents new
filter sessions, while an active session can still be accepted or cancelled.
`LogView` remains the content-level composition for hosts building custom panes;
`LogPane` wraps that same viewer rather than implementing another log renderer.
The framework neither owns log collection nor reads/writes files. Timestamps,
retention, privacy, rotation, persistence and snapshot refresh are host policies.
Hosts push changed snapshots through `LogPane::update` (or `LogView::update` for
custom compositions) on the event loop. Stable entry IDs anchor wrapped scrolling
and filter-cancel restoration across insertions;
retention that removes the anchor clamps the viewport. The view never subscribes
to a worker or logger itself. A host can poll an in-memory revision and clone
changed snapshots only while the log pane is open. The background example
pushes new worker failures directly.
The same viewer can display an in-memory list or the last entries of a log file.

## Commands and destination completion

`goto` is one application command. Do not register one command for each screen
definition or record. Ordinary command discovery stays small; the catalog provides
destination suggestions only while completing `goto` arguments. The public
`commands::arguments` helper preserves argument text for the destination resolver.

`ScreenCatalog::complete` returns `Destination<Route>` values. A completion without
a route fills an incomplete template such as `record `; a completion with a route
represents a concrete destination. The input expression and description are
presentation, not identity. Use the attached typed route when selecting a result.
The host's resolver checks parameter syntax, existence and required context.
Completion is not authorization or a substitute for validation during loading.

The playground shows `goto` in both command styles. `:goto` then Enter offers
definitions. Typing `:goto record ` searches record destinations; Tab fills the
selected expression, arrows choose a result, and Enter opens it. Record IDs are
one-based in expressions and resolved in the current example's model context.
Descriptions contain the current record names and can be searched. Invalid input
stays in the command interaction with an actionable error and no navigation.

Command aliases may end in a single `!` for explicit force actions (for example,
`q!`); canonical command names remain lowercase words or camelCase. Force semantics
are host-owned, never inferred from the suffix.
Command aliases are declared on `Command`; `Commands` validates them against
other names and aliases. `Commands::complete` resolves exact names/aliases before
fuzzy matching, while the picker shows only each command's canonical name.

Completion providers own filtering, limits and model lookup. The shared command
menu prioritizes exact destination expressions, then name prefixes, then other
fuzzy name matches ahead of description-only matches. It preserves provider order
within each rank and for an empty query, without filtering provider results again.
The playground caps record suggestions at 50 after filtering; it never turns all
records into global commands. Other apps can compose a different input/list/preview
arrangement over the same catalog and router APIs.

## Ownership boundaries and checks

- Framework: reusable state machines, typed route/history contracts, input,
  completion interfaces, focus, keymaps and composable rendering primitives.
- Application: concrete route types, model IDs, data access, validation, loaded
  view state, pane resources, workers, model revisions, titles, layout, command
  actions and transition/draft policy.
- Playground: public-API examples using synthetic in-memory data only. It must
  avoid personal documents, credentials and private state.

Keep route and definition tests independent of terminal rendering. Cover exact
identity, parameterized destinations, failed loads preserving history, dynamic
titles, explicit parents independent of visit order, root/cycle/error cases,
Back/Forward state restoration and branch replacement. Add focused PTY
coverage for the real command/keyboard/mouse workflows, then visually inspect the
result. Do not build a second router in an example or a widget.

See [UI styling](ui-styling.md) for visual conventions and the
[framework README](../README.md) for commands and component APIs.

## Table columns

A `Column` couples a host row formatter with a typed sort key, or explicitly
opts out via `unsortable`. The builder requires this choice at compile time.
Hosts pass raw row projections and stable IDs into `Table::new`; they do not
attach sort keys later by column index. Formatting never determines ordering.
The framework caches styled cells and sort ranks at construction, then releases
the host rows and closures. Render and navigation paths perform no model queries.

Sorting remains a presentation operation on visible IDs, preserving marks,
filter membership, current identity and footer totals. Hosts decide whether an
explicit sort action also moves the cursor to the first result. Disabled columns
are absent from sort choices and rejected by `Table::sort`. Application-specific
keys, money/date semantics and missing-value policy stay with the host column.

## Inline charts

`chart::fraction_bar` renders a bounded fractional-cell bar from a normalized
ratio. Hosts choose the normalization and supply values; financial calculations
and missing-value policy stay in the application. Use the shared `Role::Chart`
when composing it into a table cell.

### Optional form controller

`FormSession` composes Form, Focus and a scoped keymap for normal-mode field
movement, insert-mode text/select editing, paste and click-to-focus. Hosts may
use the pieces directly instead. Configure counted motions using KeymapOptions
consistently with the app. The form exposes per-field changes and original values;
placeholders are display-only. Submission returns an action: validation, previews,
revision checks and persistence remain host responsibilities. Keep prepared data
in a separate pane resource; taking its value invalidates older pending reads.


Forms provide `:w` (`Action::Save`) and `:wq` (`Action::SaveClose`) by default.
`FormSession` owns the local command input, completion and cancellation; it emits
intent without saving or clearing a dirty draft. Hosts validate and persist,
acknowledge success with `mark_saved`, and close only after a successful SaveClose.
A host with a larger command catalog opts into `with_host_commands` and includes
`form::commands()` in that catalog. This preserves app commands and input-placement
policies without re-declaring the form command names or meanings.


`ChoiceDialog::multi_action` is an optional multi-select composition: Normal-mode
Space changes marks and Enter returns all marked stable IDs, including hidden
marks. Enter during filtering accepts only the filter. Hosts decide whether an
empty selection is valid; filtering never silently narrows the selected set.

### File selection

`file_browser::FileBrowser` composes the native choice table, text input and stable
path selections over host-supplied `Entry` values. It returns Browse/Accept/Close
intent; it never enumerates directories, opens files or decides allowed formats.
The host owns recursive search limits, symlink policy, path resolution and async
listing resources. Marks survive directory changes and filtering. Filter Enter
accepts only the filter; selection confirmation returns the complete marked set.

`ChoiceDialog::focus_at` and `CommandDialog::focus_at` use the rendered row hitboxes.
They select without activating; the host decides activation delay and cancellation.
Multi-select hosts may toggle marks instead. FileBrowser exposes the same hit testing
while protecting active path/filter inputs. Mouse activation and keyboard Enter
should dispatch the same application action.

### Optional period picker

The `period-picker` feature exposes `PeriodPicker`, a composition of FormSession,
SelectInput, TextInput and Help. It owns only the draft, focus and validated preview.
Hosts provide presets, the applied range and explicit reference date/year/week-start;
only `Outcome::Apply` changes a report. No report query, history-bound discovery or
model load occurs in the picker. Invalid drafts remain editable; cancellation drops
them. The `myr-period` crate owns pure, shared CLI/TUI calendar semantics.

Applied relative expressions become concrete inclusive dates. Unrestricted bounds
remain `None` in the resolver. The host chooses the format for open bounds. Dynamic saved views are outside this component's policy.

Commands opt into argument text with `Command::with_arguments`. `CommandDialog`
returns `Invocation(action, arguments)`; validation and execution belong to the
host. Hosts can call `set_error` to keep invalid input editable. Plain commands
retain their existing action behavior and never silently consume extra arguments.

The period picker selects the first host preset whose resolved bounds equal the
applied range, using its supplied calendar context. Invalid presets are ignored
for matching; unmatched ranges show Custom range. Opening never rewrites the frozen
expression or changes the report. Apply/Enter and `:wq` emit an Apply outcome with
`close: true`; `:w` emits `close: false`. Cancelling after a save keeps that saved
range, while later unsaved edits are discarded.

## Declarative layout configuration

The [workspace architecture](../../../docs/architecture.md) separates the shared
`myr-layout` contract, `myr-language` source handling and runtime binding. The
framework facade uses these same model types and resolver; the LSP has no terminal
dependency.

`layout` is an optional composition over existing panes and focus. Its validated
Rust model, settings precedence and routing integration are documented in
[Declarative layouts](layout.md). It describes geometry and presentation policy;
models, requests and mutable per-visit widget state stay outside configuration.
Settings-only screen overrides inherit all layouts; a supplied layout replaces
the entire default/variant set. User pane settings take precedence over app
screen defaults, then user screen overrides win. Preserve provenance when
resolving settings instead of flattening them into a new source document.

Application configuration files can define screens and pane defaults using the same
parser as user overrides. `ApplicationDefinition` combines those declarations with
Rust-registered pane capabilities; resolving a user document retains all four
layers and their sources. Applications embed their definition file in the binary
(`include_str!` in the example); Rust still registers widget implementations and
capabilities. Only the user override file is mutable runtime input. The example
reads it on startup, then opts into `ConfigWatcher` for live reload. Only an explicit
configuration-edit command may create sparse override blocks; loading and reloading
never rewrite the file. The original Rust-only
composition remains available with `--rust-defaults`.


`ConfigWatcher` reads, debounces and validates the explicitly selected user file on
an optional worker. It delivers bounded, complete candidates and sourced errors,
without logging to the terminal or owning the active configuration. The host stages
view changes on the event loop and keeps the last good configuration on failure.
There is no model loading or router mutation in the watcher. Automatic polling can
be disabled independently of explicit reload requests.

The example reconciles every retained visit by screen name and keeps each pane's
widget state. Removed panes retain hidden state; removed user screens retain their
last layout for existing history visits, but leave destination completion. New
configurations wait for transient inputs/dialogs to close. This is a demonstrated
host policy, not a requirement to delete or recreate views. Hosts with drafts and
pending writes must preserve those independently of layout membership. See the
[reload contract](layout.md#live-user-configuration) for timing, errors and controls.


### Configuration editing and validation

With `layout-config`, `ApplicationDefinition::validate_file` uses the same pane
catalog, four-layer resolution and widget validators as live reload. Applications
apply any additional policy to that result before publishing or reporting success.
Validation is read-only and must not open domain databases or run model queries.

`layout::edit_commands` and `layout::edit_help` share command metadata. Hosts add
configuration help only when editing is available, under their application, screen
and focused-pane sections. Both pane commands belong to the pane section; their
descriptions distinguish all-screen defaults from screen-specific overrides.
`Help::with_commands` displays command-only actions without introducing keybindings.

`EditScope` identifies application-wide overrides, a global pane block, a screen
block, or a pane inside one screen. `ApplicationDefinition::prepare_buffer` opens
a private temporary `EditBuffer`; preparing or closing an untouched buffer does
not create or modify the user file. The buffer shows the active values for the selected scope as editable,
pretty-printed JSON5, including resolved widget defaults and screen layouts.
Pane scope shows defaults across screens; screen-pane scope includes every layer
on that screen. Only settings exposed by the application's widget contract can
be validated or discovered; there is no fixed table schema or `app` declaration.

`EditBuffer::sync` compares parsed settings and layouts against the last successful
buffer baseline, applies only those changes to user overrides, and validates the
complete candidate with the normal resolver. Unchanged inherited values and
layouts are not pinned; untouched explicit overrides remain intact. Deleting a
setting or changing it back to its inherited value removes that override.
Nested settings are patched at member/value source ranges, preserving unrelated
comments and formatting. Screen-pane edits cannot affect sibling panes or layout.
A changed screen layout replaces its grid and all variants. Global buffers can
also repair an invalid user file; that recovery buffer necessarily shows the
invalid source until a valid save is available.

Sync compares the destination with the last synchronized contents before atomic
replacement. Conflicts and invalid drafts leave the destination untouched. The
buffer remains available for correction; hosts must retain it after editor errors
and may add diagnostic comments with `annotate_error` after the editor closes.
Symlink targets and existing file permissions are preserved. Buffer comments are
guidance; comment-only edits do not change stored overrides.

`ConfigEditor` supplies the shared open/poll/finish lifecycle, retains failed drafts
for reopening, and supports explicit discard while inactive. Hosts capture the logical focused pane before opening a command menu, retain the
buffer, and pass its editor command through `editor::Request`. While a floating
editor is open, `EditBuffer::poll` checks for changed saves at a bounded interval;
valid saves trigger normal user-file live reload. On editor return, run a final
sync, including after a nonzero exit, and request reload after a successful sync.
Keep editor-process failures distinct from validation/conflict diagnostics.
Generic terminal suspension and multiplexer hosting do not own configuration
write-back or model saves. Legacy `prepare_edit` is a direct-file helper; the
interactive editing flow uses `prepare_buffer`.

`EditBuffer::command` embeds and stages the framework's Neovim syntax runtime
beside the draft when the editor executable is `nvim` (`nvim.exe` on Windows).
The startup command runs after personal initialization and before caller commands,
without interpreting filesystem paths as editor code. Runtime lifetime follows the
buffer, including retained failed drafts. `TUI_EDITOR_HIGHLIGHT=0` disables the
integration. Generic editor commands, other editors and wrappers are unchanged;
this policy belongs to config editing, not the terminal or multiplexer host.


### External editor hosts

`editor::Request` opts into floating external editors through
`Application::take_editor_request`. `editor_finished` receives the editor's exit
status, including nonzero exits; `editor_notice` receives fallback diagnostics.
The runtime continues drawing and ticking while a floating editor runs. The
separate `take_terminal_command` hook always suspends for arbitrary foreground
commands. Neither API treats a successful edit as a model save.

Automatic selection uses the originating Zellij session/pane or Rex session/block.
For nested environments, the nearest supported process ancestor wins; an inner
tmux or ambiguous ancestry uses suspend. Hosts may select `OpenMode` explicitly.
Rex uses a new floating layer in the origin block's window, verifies the host, and
closes only its own block. Zellij uses the origin pane's tab and an owned floating
terminal. All CLI output is captured. Missing capabilities, unavailable servers
and failed launches fall back to suspend. A private launch acknowledgement prevents
a delayed floating launch from racing that fallback. Once acknowledged, editor
failure or pane closure returns an error without opening another editor.

Only one external editor runs at a time. Hosts retain its draft and completion
owner independently of current screen focus, prevent conflicting editor requests,
and report completion in the owning pane. `Editor::prepare` marks an unread edit
as dirty until completion. Runtime shutdown cancels the editor and closes its owned
pane before the host drops temporary drafts; it never terminates the multiplexer
server or session. Config watchers may apply valid live edits while the editor is
open; hosts still request a final reload on completion.

`Request::from_environment` accepts `TUI_EDITOR_MODE=auto|zellij|rex|suspend`
(default auto; unknown values conservatively suspend). `TUI_ZELLIJ` and `TUI_REX`
can name CLI executables outside PATH. App code can instead set request fields.
Floating editors currently require Unix and UTF-8 arguments; unsupported requests
use suspend with the original `Command`. CLI launch/control calls have bounded
waits, but the editor itself has no execution deadline.

Durable configuration draft recovery is opt-in through `ConfigEditor::with_recovery`.
The host owns the private storage location and notices; the framework owns the
scoped baseline, save journal, locking and conflict checks. See
[recovery](../../../docs/config-recovery.md). Recovery never changes domain state.
