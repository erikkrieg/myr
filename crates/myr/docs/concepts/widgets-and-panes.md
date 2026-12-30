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

**A widget draws content and handles input. A pane gives it a place on screen.**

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

Build a `TableModel` from the app's records. Pair each record with one
searchable `Item`. Two panes can share the formatted cells and search index
while keeping their own filters, sort orders, selections and scroll positions.

```rust
use myr::{
    picker::Item,
    table::{Column, Direction, TableModel},
};

let disks = [(1, "System", 42_u64), (2, "Archive", 128)];
let model = TableModel::new(
    vec![
        Column::text("Disk", |r: &(&str, u64)| r.0.to_owned().into()).unsortable(),
        Column::value("Used", |r: &(&str, u64)| format!("{} GiB", r.1).into())
            .sort_by(|r| r.1)
            .default_sort(Direction::Descending),
    ],
    disks.into_iter().map(|(id, name, used)| (Item::new(id, name, ""), (name, used))),
).unwrap();

let mut left = model.widget();
let right = model.widget();
left.rows_mut().select(&1);
assert_eq!(left.rows().current(), Some(&1));
assert_eq!(right.rows().current(), Some(&2));
```

Keep each `TableWidget` between draws. Press `/` to filter or `s` to sort.
Set `TableOptions::activate` to have Enter return the selected ID.
To link the panes, pass that ID to the other widget's `rows_mut().select`.

When the records change, call `replace_model(&next)?` on each widget.
If only the readings change, `refresh(table, None)` reuses the search index.
See [table updates](../reference/tables.md#retain-table-interaction) for
application-managed filtering and [view snapshots](../reference/tables.md#share-a-model-between-views)
for navigation history.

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

A [configured screen](../recipes/input-routing.md#route-a-configured-screen)
already has Help and Commands. Register actions once and Myr uses the focused
pane's bindings in both. For a standalone palette, use `CommandDialog`.

```rust
use myr::{
    Widget, commands::{Command, Commands}, interaction::{CommandDialog, CommandResult},
    keys::Action, theme::Theme, widget::{Event, Outcome},
};

let pause = Action::Custom("pause");
let command = Command::new("pause", "Pause sampling", pause);
let commands = Commands::new(vec![command]).unwrap();
let mut palette = CommandDialog::from_commands(commands, Theme::new(true));

let now = std::time::Instant::now();
palette.event(Event::Paste("pause".into()), now);
let result = palette.event(Event::Action(Action::Accept, 1), now);
assert!(matches!(result, Outcome::Message(CommandResult::Action(a)) if a == pause));
```

Render with `Pane::with_widget`. The palette handles aliases, arguments
and completion. Your app handles `Action`, `Invocation` or `Close`.
Use `update_actions` to refresh choices while keeping the query and any
selection that still matches. Call `reset_input()` after success. Escape
clears the query, error and selection before returning `Close`.

For `.myr` settings, register `CommandDialog::<()>::spec` and call `draw`.
For [`:go` and `:goto`](navigation.md#use-one-path-for-new-visits), register
`Command::go` and use `CommandDialog::new(commands, catalog, route, theme)`
with `view(catalog, route, theme)`. This [route-aware palette](../reference/utility-panes.md#commands)
completes destinations and returns `CommandResult::Destination`.

If you manage input yourself, `UtilityPanes` tracks the opener.
[Complete the utility message](../recipes/input-routing.md#include-framework-panes)
before handling a command so it reaches the original widget.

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
| Pane belongs to another size variant or the screen's floating list | Open it as a float |
| A detail/editor pane has no required record context yet | Show an empty state |
| Floating task closes | Restore the previous focus scope |

A configured screen provides [`:panes`](../recipes/omitted-panes.md).
It can show one floating pane at a time. Closing a float keeps the widget's
state. Escape cancels an active filter or selection before it closes a float.

Use `PaneHost<W>` when one event-loop slot serves multiple retained panes:

| Operation | Effect |
| --- | --- |
| `stash(id, &mut active)` | Retain the current widget, including its filter and selection |
| `activate(id, &mut active, &mut focus)` | Resume it and remember the previous focus target |
| `resume(id, &mut active)` | Resume after focus has already moved |
| `restore_focus(id, &mut focus)` | Return focus, falling back if the old target disappeared |

For a custom event loop, [`InputDispatcher`](../recipes/input-routing.md#dispatch-to-the-retained-widget)
resolves keys and routes through `PaneHost`. If you already decode keys,
call `PaneHost::route_event` to let the widget handle the event before
trying pane navigation. Use `PaneHost::navigate(&mut focus, Action::Escape)`
to close a float in response to a message. Closing it leaves screen history
and domain data unchanged.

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

let title = String::from("saved records");
let metadata = PaneMetadata::new(PaneId("records"), title, Some('r'))?;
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

Implement `PaneWidgets::select` once for the screen. The returned
`WidgetRef<AppMessage>` maps each widget's output into an app message.
Myr reuses that selector for drawing, input, help and settings.

- Use [`WidgetRef::retained`](../recipes/input-routing.md#route-a-configured-screen)
  for a stable widget such as a table.
- Use `WidgetRef::view` for a fresh view or a widget that depends on the
  selected record. Myr applies settings each time it selects the view.

The settings decoder must match the underlying widget, including through
`ActionPanel` and `#[derive(Widget)]` wrappers. A mismatch reports the
source location before calling `configure`.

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

For a manual catalog-wide update, use `AppSession::configure_widgets`.
In a custom reload loop, [validate every affected widget](../recipes/configuration.md#reload-without-losing-a-draft)
before applying settings.

A settings change should preserve drafts, selection and scroll position.
The app decides when to create a fresh draft. Settings types must be `'static`,
but widgets and their data can remain borrowed.
