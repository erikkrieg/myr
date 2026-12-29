# Widgets and panes

[Documentation](../guide.md) / [Concepts](../architecture.md) / Widgets and panes

<details>
<summary>Table of contents</summary>

- [Compose the two](#compose-the-two)
- [The widget contract](#the-widget-contract)
- [Tables include their interaction](#tables-include-their-interaction)
- [Choice lists include their interaction](#choice-lists-include-their-interaction)
- [Commands with or without routes](#commands-with-or-without-routes)
- [Settings belong to the widget contract](#settings-belong-to-the-widget-contract)
- [Fixed and floating are placements](#fixed-and-floating-are-placements)
- [Share the rendering loop](#share-the-rendering-loop)
- [Give panes discoverable focus keys](#give-panes-discoverable-focus-keys)
- [Runtime pane titles and help](#runtime-pane-titles-and-help)
- [Compose different widget types](#compose-different-widget-types)

</details>

**A widget does something. A pane gives it a place on screen.**

A document preview might wrap text, scroll, and emit an Open message. Its pane
supplies the title, border, position, and focus treatment. You can move that preview
from a grid into a floating pane without changing its document model.

## Compose the two

With the `derive` feature, a wrapper can delegate widget behavior to one field:

```rust
use myr::{Widget, text::TextView};

#[derive(Widget)]
struct Notes<'a> {
    #[widget]
    content: TextView<'a>,
}
```

Then compose it with a pane while drawing:

```rust,ignore
Pane::new("notes")
    .focused(focused)
    .with_widget(&mut notes)
    .draw(frame, area, theme);
```

*Drawing fragment: `notes`, `frame`, `area`, `focused`, and `theme` come from the host.*

`with_widget` accepts an owned or borrowed widget. `Pane::render` is the lower-level
alternative: draw the frame and receive the content rectangle for custom rendering.

Use `pane.controls_area(area)` to size a line above the widget and position
its click targets. Call it after setting the titles and border, then pass the
line to `pane.controls(line)`. The pane reserves that row when it draws.

## The widget contract

| Part | Responsibility |
| --- | --- |
| `render` | Paint into the content area the pane supplies |
| `context(pane)` | Supply the widget’s current input mode and kind; `None` uses host focus |
| Input, actions, bindings | Handle interaction and expose available actions |
| `Settings` / `configure` | Apply validated presentation settings without resetting interaction state |
| `Message` | Return intent for the app to interpret |

The derive forwards this behavior to the marked field. It does not generate a data
model, persistence, or application routing. Implement `Widget` directly for custom
behavior, or compose an existing widget as [the starter](../getting-started.md)
does with `FormSession`.

> [!IMPORTANT]
> Retain widgets or their state between frames. Recreating a widget on every draw
> can lose a filter, caret, selection, or scroll position.

## Tables include their interaction

Retain a `TableWidget` to get table controls, filter editing, sort selection,
keyboard input, mouse input, and contextual bindings together:

```rust
use myr::{
    Widget,
    picker::Item,
    table::{Column, Direction, Table, TableOptions, TableWidget},
};

let records = vec![(1, ("System", 42_u64)), (2, ("Archive", 128))];
let items = records.iter().map(|(id, (name, _))| Item::new(*id, *name, "")).collect();
let table = Table::new(vec![
    Column::text("Disk", |r: &(&str, u64)| r.0.to_owned().into()).unsortable(),
    Column::value("Used", |r: &(&str, u64)| format!("{} GiB", r.1).into())
        .sort_by(|r| r.1).default_sort(Direction::Descending),
], records, None).unwrap();
let mut disks = TableWidget::from_items(table, items).unwrap();
assert_eq!(disks.rows().current(), Some(&2));
disks.configure(&TableOptions { activate: true, ..Default::default() });
```

Render with `Pane::with_widget(&mut disks)`, forward widget events, and include
`disks.bindings(pane_id)` in contextual help. `/` edits the filter; `s` opens
an in-pane sort chooser. The same controls work when the pane floats. Enabling
`activate` makes Enter return the selected record ID for the app to interpret.

| Option | Default behavior |
| --- | --- |
| `filtering` | `true` enables the filter control, input and binding |
| `sorting` | `true` enables the sort control and chooser when the table has sortable columns |
| `multi_select` | `true` enables marks and visual selection, including for copying rows |
| `activate` | `false` suppresses row activation messages |
| `filter_input` | `BottomBorder` places the filter input on the pane's bottom border |

Selection is independent of activation or bulk editing. Set `multi_select: false`
for a single-choice table; disabling it clears marks and leaves Visual mode.

Disabling sorting hides its interaction; it preserves the current order and sort
choice. Disabling filtering clears the query. Applying unchanged options preserves
an in-progress interaction. `replace_items(table, items)` updates a locally
filtered table while retaining its query, sort, cursor and scroll state; a filter
cancel uses the latest records. For [live readings](../reference/tables.md#retain-table-interaction),
`refresh(table, None)` keeps the search index and tracks a visual range by ID.
App-filtered projections use `session.replace(table, picker, visible_ids)`.

These Rust options do not register a `.myr` schema or expose column configuration.
The app decides which settings to decode and forwards them through `configure`.
For custom controls, keep using the lower-level `TableSession` or `Table::view`.

## Choice lists include their interaction

`ChoiceDialog` also implements `Widget`. Compose it with `Pane::with_widget`,
forward `Event` values and use `bindings(pane_id)` for help. It handles list
motions, `/` filtering, text editing, paste and mouse input. Escape cancels an
active filter before requesting close; Enter accepts the filter before accepting
a choice. The app receives `ChoiceResult::Accept(id)` or `ChoiceResult::Close`
and decides what happens next.

For multiple choices, pass `dialog.multi_select()` as the widget. This borrowed
view retains the same query, cursor and marks. Space or a row click toggles a mark;
Enter returns `ChoiceResult::Accept(Vec<Id>)`, including marks hidden by filtering.
An empty selection returns an empty vector. Enter while filtering only accepts the
filter; Escape cancels it before requesting close.

Both views use `ChoiceSettings` for filtering and input placement. Register
`ChoiceSettings::registration()` to expose `filter.enable`, `filter.location` and
`input` in `.myr`. Selection cardinality remains an app decision because single
and multiple choices produce different result types.

`FileBrowser` uses the same `ChoiceSettings` and widget dispatch. Give each entry a
native path and a display label. Two names can look identical in the terminal.
When the user opens a directory or moves to its parent, load the
`Outcome::Directory(path)` target directly and call `replace` with the new listing.
Interpret only `Outcome::Browse(text)` as user input. See the
[file browser outcomes](../reference/interaction.md#selection-and-files).

Space or a file click toggles a mark, Enter opens a directory or accepts files,
`o` edits a path, and `:confirmFiles` accepts marks hidden by filtering. Yank copies
marked paths (or the focused path) without confirming them.

The convenience `render(frame, area, theme)` still draws a focused floating
chooser. Use the widget interface when the same choices can occupy a fixed pane.

`PeriodPicker` implements `Widget` behind the `period-picker` feature. Use it with
`InputDispatcher` for expression editing, preset selection, help, and `:w` / `:wq`.
It emits a validated `Range` and a close intent; the app applies the period to its
reports. `FormSettings` configures its editor integration.

## Commands with or without routes

For an app that only needs commands, use a `CommandDialog` directly as a widget:

```rust
use myr::{commands::{Command, Commands}, interaction::CommandDialog, keys::Action, theme::Theme};
let commands = Commands::new(vec![Command::new("pause", "Pause sampling", Action::Custom("pause"))]).unwrap();
let mut palette = CommandDialog::from_commands(commands, Theme::new(true));
```

Render with `Pane::with_widget`, forward events and handle `CommandResult::Action`,
`Invocation` or `Close`. `update_actions` refreshes the available commands while
preserving the input and a still-available selection. The palette handles aliases,
arguments, completion, navigation and input editing; the app performs each action.
Call `reset_input()` after a successful command to clear its query, error and
selection while retaining the catalog and presentation. Escape clears the input,
error and selection before returning `Close`, so reopening starts empty.
Register `CommandDialog::<()>::spec` and call `draw` to apply `.myr` pane settings.

Apps with screen navigation use `CommandDialog::new(commands, catalog, route, theme)`
and `view(catalog, route, theme)`. Register `Command::go` for
[`:go` and its `:goto` alias](navigation.md#use-one-path-for-new-visits).
The adapter completes destinations and returns `CommandResult::Destination`.
Command-only apps need no route or screen catalog.

For a command-only app, `UtilityPanes` coordinates help and commands together:

```rust,ignore
let mut utilities = UtilityPanes::new(HELP, COMMANDS, RECORDS, theme)?;
utilities.refresh(active_pane, &active_actions, ["Focused pane", "Screen", "App"], theme)?;
```

Register both with [`PaneCatalog::with_utilities(HELP, COMMANDS, panes)`](../recipes/configuration.md#register-the-available-panes).
Use `utilities.widget(id)`
for input/discovery and `utilities.draw(...)` for configured drawing. The host opens
both through its existing `PaneHost`; users can place either in a grid or float.
Refresh from the active app widget before opening one and while utilities are unfocused.
Help and command navigation retains that source, including when switching between them.

With `ConfigSession`, complete utility messages through the same input composition:

```rust,ignore
let intent = session.input(&mut input, &mut host, &mut focus)
    .complete_utility(&mut utilities, message, screen.layout(), terminal_size)?;
```

This restores the originating pane, resets pending keys, and handles framework
commands such as `:theme` and `:navigationKeys`. It returns `None` on cancellation
or when the origin disappeared. Errors return to the host for display.
Dispatch a returned `UtilityIntent::Action` through the restored widget; handle
`UtilityIntent::Invocation` in app logic with its original arguments.

For lower-level composition, `utilities.complete(message)` and
`UtilityReturn::restore(...)` remain available separately. Acceptance and cancellation
clear command input; help retains its filter and scroll position.

Apps with route-aware completion can continue composing `CommandDialog<R>` and
`CommandView` directly; the helper does not own routes or interpret app commands.

## Settings belong to the widget contract

Suppose a custom document widget uses a table internally. Its public settings
could expose just `previewLines`, while keeping its table columns fixed.

```json5
{
  title: 'documents',
  previewLines: 8,
}
```

| Setting | Decoded by |
| --- | --- |
| `title`, `border`, `floating`, `focusable` | Pane appearance and focus policy |
| `previewLines` and other app-defined keys | The registered widget settings decoder |

With `layout-config`, `WidgetSettings::for_widget::<W>(defaults)` takes an
`Options` object and decodes the merged values as `W::Settings`. That type must
implement `serde::de::DeserializeOwned + Send + Sync + 'static`. The widget can
still borrow the app's data. Its schema decides whether to reject unknown keys.
See [how to bind typed widget settings](../recipes/configuration.md#bind-typed-widget-settings)
for a complete example using `TextView`.

**Decode first, apply second:** resolve all settings, stage any dependent view
changes, then publish a complete candidate. A failed decode leaves the current
configuration and widget state intact. Custom decoders decide whether to accept
JSON5 values such as `null`, `Infinity`, and `NaN`.

## Fixed and floating are placements

```text
pane help { floating: {position: 'center', width: 90, height: 26} }
screen overview [documents help]
screen focused { floating: ['help'] } [documents]
```

Help is fixed on `overview` and starts closed on `focused`. Both placements use
the same catalog widget and pane settings. The screen list determines availability;
the pane object determines floating geometry.

| Situation | Host behavior |
| --- | --- |
| Action opens a pane already visible in the grid | Focus the existing instance |
| Pane is registered but absent from the grid | Open it using floating placement |
| A detail/editor pane has no required record context yet | Show an empty state |
| Floating task closes | Restore the previous focus scope |

`PaneHost` and the shared `:panes` chooser make omitted and configured floating
panes reachable. One configured float is active per host; widgets remain retained
when switching or closing it. [Wire up temporary pane access →](../recipes/omitted-panes.md)

Use `PaneHost<W>` when one event-loop slot serves multiple retained panes:

| Operation | Effect |
| --- | --- |
| `stash(id, &mut active)` | Retain the current widget, including its filter and selection |
| `activate(id, &mut active, &mut focus)` | Resume it and remember the previous focus target |
| `resume(id, &mut active)` | Resume after focus has already moved |
| `restore_focus(id, &mut focus)` | Return focus, falling back if the old target disappeared |

The app supplies the geometry and decides when to retain or discard a widget.
A pane absent from the fixed focus targets can use floating geometry. Hosts using
nested floating focus scopes still push/pop those scopes with `Focus`.
`InputDispatcher` combines the active widget bindings with host bindings, resolves
keys and routes through `PaneHost`. Use the same `active(...)` snapshot for help
and command discovery. In Pane mode it bypasses widget input. It returns unhandled
application actions and mouse focus requests for the host to interpret.
[Wire up shared input dispatch →](../recipes/input-routing.md)

`PaneHost::route_event` remains available when the app already decodes keys. It
gives widget input first refusal, then handles unconsumed pane navigation.

Escape first cancels a filter, sort chooser or selection. An idle widget returns
`Ignored`, allowing the host to close its float and restore screen focus. A
widget's `Message` passes through unchanged; if it requests closing, the app can
use `PaneHost::navigate(&mut focus, Action::Escape)`. Navigation changes neither
domain data nor screen history.

`Event::from_dispatch` converts resolved actions and text keys to widget events;
pending key sequences produce no event. `Widget::context` works through borrowed
widgets and `#[derive(Widget)]` wrappers.

Register **every** app-created pane, including help, commands, logs, history, and
editors. A layout should not reject a registered pane because the original app
screen did not happen to place it there.

## Share the rendering loop

In a [configured app](../recipes/input-routing.md#use-the-configured-defaults),
`self.draw_screen(frame, &header, Self::footer)` arranges the panes between
your header lines and a one-line footer. The full terminal size selects the
responsive grid. Each pane must fit its share of the remaining body.

For a custom header or an anchored dialog, use `prepare_screen`. It reserves
the same rows and draws any resize guidance. The returned `ScreenFrame` owns
its rectangles, so the app can freely borrow its state between steps.

```rust,ignore
let screen = self.prepare_screen(frame, 1, Some(BOARD));
frame.render_widget(self.title(), screen.header);
let actions = self.current_actions();
let context = self.draw_widgets(frame, screen.panes);
let status = self.footer(context, &actions, screen.footer.width);
frame.render_widget(status, screen.footer);
```

*Drawing fragment. The app defines `title` and `footer`. The active float
stays inside the fixed `BOARD` pane when visible. Pass `None` to use the body.*

For a different frame layout, pass your own body rectangle to
`self.controls().prepare(content)` or `prepare_anchored(content, Some(BOARD))`.
Draw your resize message if `panes.error()` reports a failure. Always pass
the panes to `draw_widgets` so an open dialog can still appear. Myr draws
built-in panes, uses the same `PaneWidgets::select` as input for content and
reports drawing errors through `set_error`.

Use `PaneWidgets::decorate` for controls, titles and footers. For a custom
drawing pass, `self.draw_panes(frame, panes, Self::draw_content)` calls your
function for each content pane. Inside that function, you can delegate
ordinary panes to `self.controls().draw_widget(frame, render)`.

For a custom rendering loop, `PaneHost::prepare` registers fixed and floating focus areas and returns an owned
`PaneFrame`. Its `draw` method renders fixed panes first, then clears and draws the
active float. The callback can borrow your whole app; the prepared frame holds no
widget or configuration references.

```rust,ignore
let panes = self.host.prepare(&self.screen, terminal_size, content, &mut self.focus);
let entered = self.context().mode != Mode::Pane;
if panes.error().is_some() {
    frame.render_widget(Paragraph::new("Enlarge the terminal"), content);
}
panes.draw(frame, theme, entered, |frame, render| self.draw_pane(frame, render));
```

*Drawing fragment: `content` is your rectangle inside the frame, excluding app
headers and footers. `terminal_size` is the full terminal size used by layout
conditions. Prepare a fresh frame on every draw.*

For composite content that needs several pane rectangles together,
`panes.fixed_targets()` exposes the prepared geometry, including passive panes.
It excludes the active float and is empty if the fixed layout cannot fit. Reuse
these targets instead of arranging again or reading only focusable panes from `Focus`.

Inside `draw_pane`, use `PaneRender::draw_builtin` with `layout-config` enabled:

```rust,ignore
let settings = self.screen.pane(render.id).unwrap();
if let Some(result) = render.draw_builtin(
    frame, settings, self.configuration.session_mut(), Some(&mut self.utilities),
) {
    if let Err(error) = result { self.error = Some(error.to_string()); }
    return;
}
render.presentation.pane(settings)
    .with_widget(self.widgets.select(render.id))
    .draw(frame, render.presentation.area, render.presentation.theme);
```

| Part | Owner |
| --- | --- |
| Responsive geometry, focus areas, fixed/float order and float clearing | `PaneFrame` |
| Theme/pane choosers, optional help and commands | `draw_builtin` |
| Titles with shortcuts, loading indicators, controls, footers and widget selection | App callback |
| Models, settings application, navigation and persistence | App |

`draw_builtin` returns `None` for app content. Pass `None` for utilities when you
compose help or commands yourself. An error still counts as handled content, so it
must not fall through to the app's widget selector. For a pane with a shortcut, use
`render.presentation.pane_with(settings, PANES.get(render.id))`. The configured
title highlights the shortcut only if the letter still appears with matching case.

A fixed-layout size error still allows the active float to draw. The helper does
not apply settings, create widgets, change history, or apply modal dimming; the
terminal runner continues to apply configured overlays. The lower-level
`PaneHost::arrange` and individual pane drawing APIs remain available.

## Give panes discoverable focus keys

```rust
use myr::{focus::PaneId, pane::Pane, pane_set};

let panes = pane_set![
    (PaneId("documents"), "documents", 'd'),
    (PaneId("preview"), "preview", 'v'),
];
let documents = Pane::from_definition(panes.get(PaneId("documents")));
let bindings = panes.bindings();
```

Install those bindings in the host keymap and handle `Action::FocusPane(id)` with
`Focus::focus_visible(id)`. The same declarations supply title mnemonics and help.

The macro checks exact-case characters, duplicate keys/IDs, and reserved Normal-mode
keys at compile time. `Keymap::new` checks conflicts with other app bindings.
Typing modes keep letters as text; floating scopes prevent background pane shortcuts.

<details>
<summary><strong>Focus and geometry rules for custom hosts</strong></summary>

- Clear old geometry with `Focus::clear_areas` before registering visible targets.
- Use `Focus::set_area` and `ensure_visible`; hidden panes cannot retain active focus.
- `target_at` hit-tests only the active scope, including borders.
- Directional focus favors overlapping neighbors, then distance and edge alignment.
- Floating tasks push/pop a focus scope. Passive hints do not take focus.
- Pane focus and floating placement never create screen-history entries.
- `Pane::with_title` preserves the declared shortcut when its exact character is
  present. Apps requiring a mnemonic must validate renamed titles.

</details>

**Next:** [Interaction](../reference/interaction.md) · [Configuration integration](../recipes/configuration.md)

## Runtime pane titles and help

Use `pane_set!` for compile-time definitions. For titles loaded from configuration,
use `PaneMetadata` and validate the complete focus scope before applying it:

```rust
use myr::{focus::PaneId, pane::Pane, pane_hotkeys::{PaneMetadata, runtime_bindings}};

let metadata = PaneMetadata::new(PaneId("records"), String::from("saved records"), Some('r'))?;
let bindings = runtime_bindings(std::slice::from_ref(&metadata))?;
let pane = Pane::from_metadata(&metadata);
```

The same metadata supplies the title, highlighted shortcut and “Focus saved records”
help label. Titles and custom labels accept borrowed text or owned strings; generated
bindings own their labels and can outlive the configuration buffer. Pane IDs remain
stable application identifiers.

Construction rejects reserved or missing shortcuts; scope validation rejects duplicate
IDs and shortcuts. Keep the previous configuration if validation fails. Rebuild help
from the newly applied bindings when titles change. `Binding` labels and `Command`
descriptions also accept owned strings.

## Compose different widget types

When a screen chooses between a table, text, help, or custom content, return a
`widget::WidgetRef<AppMessage>` from that selection. It forwards rendering,
context, bindings, events and decoded settings to the selected widget, mapping
its messages into one application type. A low-level host configures the
selected widget explicitly.

```rust,ignore
let mut selected = myr::widget::WidgetRef::retained(&mut table, AppMessage::Open);
screen.pane(records_id).unwrap().widget.configure(&mut selected)?;
let active = input.active_for(focus.context(), &selected)?;
let available_actions = active.actions(&app_actions);
```

Use the same selection function when passing a widget to `InputDispatcher::event`.
The adapter boxes only the selected widget or borrow and the message mapping.
Use [`WidgetRef::view`](../recipes/input-routing.md#route-a-configured-screen)
when you construct the view for each call or switch between different items'
widgets. Configuration reaches the underlying widget's typed
`configure` method, including through nested `WidgetRef`, `ActionPanel`, and
`#[derive(Widget)]` wrappers. A mismatched settings registration returns a
source-located error before calling that method.

For [configured applications](../recipes/configuration.md#start-a-configured-screen),
Myr checks every widget on the destination screen before configuring any of them.
Choose the appropriate scope when managing your own widgets.

| Settings or targets | Scope |
| --- | --- |
| `screen.registered_settings()` or `screen.panes()` | All registered panes, including panes on other screens |
| `screen.screen_settings()` | This screen's fixed panes, all size variants and closed floats |
| `screen.layout().select(size).panes()` | Fixed pane targets on the current grid |

Use `layout.is_focusable(id)` to ask whether the screen includes a
focusable pane at any size. When routing input, `controls.available(id)`
also checks the app's current `Focus::set_available` flags. A pane that
appears only on a wider grid can open as a float on a small terminal.

A layout can omit optional views. To keep essential workflows usable, add
a check to the pane catalog before building the application definition.

```rust,ignore
let panes = panes.check_screens(|screen| {
    match screen.name() {
        "tasks" => screen.require_focus([EDITOR, UNSAVED]),
        "reports" => screen.allow_only(&[REPORT, DETAILS, HELP, COMMANDS]),
        _ => Ok(()),
    }
});
```

This example requires two destinations on the tasks screen. The reports
screen can use any subset of its listed panes and the built-in pickers.
The check runs on every resolved screen, including unvisited screens,
during startup and before a reload. A draft can still keep its editor
temporarily unavailable until editing begins. These Rust checks stay in
the app when you export a catalog for language tools.

Configuration decoding checks the entire catalog. By default Myr configures
only the widgets that belong to this screen. Override
`PaneWidgets::configure_when_omitted(id)` to include widgets that the
selector keeps even if every layout omits them. For example, return
`id == DRAFT` to keep a shared draft form up to date. Return `true` for
every ID only if this selector owns the entire catalog. Myr honors that
choice at startup, on navigation and on reload.

For a manual catalog-wide update use `AppSession::configure_widgets`.
In a custom reload loop, check each widget before applying any settings.

```rust,ignore
for (id, settings) in screen.screen_settings() {
    if !ConfigSession::owns_pane(id) {
        settings.widget.validate(&widgets.select(id, &model))?;
    }
}
for (id, settings) in screen.screen_settings() {
    if !ConfigSession::owns_pane(id) {
        settings.widget.configure(&mut widgets.select(id, &model))?;
    }
}
```

`select` is the app's existing widget selector used for input and rendering.
`ConfigSession` handles its own framework panes. Widgets must preserve drafts,
selection and scroll state when applying settings; the app still owns when to
create a fresh draft. Settings types must be `'static` for decoded configuration,
but widgets and their data can remain borrowed.
