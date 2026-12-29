# Route input through the active widget

[Documentation](../guide.md) / [Widgets and panes](../concepts/widgets-and-panes.md) / Input routing

Use `InputDispatcher` when widgets and application shortcuts share one event loop.
For a small keyboard app, [`terminal::Program`](../reference/interaction.md#application-controls)
can handle quitting for you.

<details>
<summary>Contents</summary>

- [Set up once](#set-up-once)
- [Route a configured screen](#route-a-configured-screen)
  - [Use the configured defaults](#use-the-configured-defaults)
  - [Disable an action](#disable-an-action)
  - [Show an application error](#show-an-application-error)
  - [Route events yourself](#route-events-yourself)
- [Dispatch to the retained widget](#dispatch-to-the-retained-widget)
- [Use the same bindings for help](#use-the-same-bindings-for-help)
- [Include framework panes](#include-framework-panes)
  - [Keep risky commands searchable](#keep-risky-commands-searchable)
- [Configure navigation](#configure-navigation)
- [Custom table controls](#custom-table-controls)

</details>

## Set up once

```rust
use myr::{interaction::InputDispatcher, keys::{DefaultBindings, Keymap}};

pub fn build_input() -> Result<InputDispatcher, String> {
    let keys = Keymap::default().with_defaults([
        DefaultBindings::Common,
        DefaultBindings::PaneNavigation,
    ])?;
    Ok(InputDispatcher::new(keys))
}
```

`InputDispatcher::default()` provides Shift+H/J/K/L, `q` and Ctrl-C.
The example adds commands, help and pane cycling. Handle `Action::QUIT`
once in the app so a shortcut and a command share the same exit policy.
Use `Keymap::application(bindings)?` for application shortcuts that take
precedence over quit keys. Start with `Keymap::new(bindings)?` to supply
all application shortcuts yourself. `set_keymap` cancels pending sequences.

| Default set | Included interaction |
| --- | --- |
| `Common` | `:` commands, `?` help in Normal and Pane modes, Escape |
| `PaneNavigation` | `p` enters Pane mode, directional keys and `w` navigate, Enter returns to the widget and Tab/Shift-Tab cycle panes |
| `ScreenNavigation` | In the `hl` profile, `h` opens the parent screen or closes a floating pane |
| `Rows`, `List`, `Input`, `Preview`, `Button` | Existing defaults scoped to that widget kind |

Retained widgets supply their own bindings to the dispatcher. Leave widget-kind
sets out of the host keymap when using these widgets, so disabled table controls
and unsupported actions stay out of help and commands. The widget-kind sets are
available for hosts composing lower-level controls. `Keymap::standard()` continues
to return every set. Repeating or reordering sets does not duplicate bindings.

## Route a configured screen

Enable `layout-config` and implement `terminal::ConfiguredApplication` for
a screen with Help and Commands. Use
[`AppSession::start`](configuration.md#start-a-configured-screen) for a single
screen or [`AppSession::start_with_router`](configuration.md#start-with-a-router)
for navigation history. Both use the initial focus as the return target.
Keep one session for the configuration runtime, pane host and both utilities
across visits. The [team directory](../tutorials/directory.md) puts the
following steps together in a runnable example.

Implement `layout::PaneWidgets::select` for your content. Myr selects its own
pickers and the two utilities. Choose the constructor by what stays in the pane.

| Contents | Return from `select` | When Myr applies settings |
| --- | --- | --- |
| The same table | `WidgetRef::retained(&mut self.table, Message::Open)` | When binding the pane and on accepted changes |
| A fresh text view | `WidgetRef::view(text, myr::widget::no_message)` | On each selection |
| A form for the current row | `WidgetRef::view(note, Message::Form)` | On each selection, even when `note` is a mutable reference |

The second argument [converts messages](../concepts/widgets-and-panes.md#compose-different-widget-types).
Use `std::convert::identity` if the message type already matches. Use
`myr::widget::no_message` for a widget whose message type is
`std::convert::Infallible`. A text view can still scroll and search.

### Use the configured defaults

Start with `ActionCatalog::configured(runtime.path().is_some())` for contextual
Help and the available configuration commands. Add your app actions, then
call `actions.add_panes(screen, &PANES)` if you use `pane_set!`.
To list your own commands first, start with `ActionCatalog::default()` and
call `actions.add_standard_commands(runtime.path().is_some())` last.
`ScreenSetup::standard(actions)?` combines the catalog's shortcuts with quit,
common commands and pane navigation. To keep those defaults and enable counts
or extra groups, use `ScreenSetup::standard_with`.

```rust
use myr::{
    actions::ActionCatalog,
    keys::{DefaultBindings, KeymapOptions},
    layout::ScreenSetup,
};

let setup = ScreenSetup::standard_with(
    ActionCatalog::configured(false),
    KeymapOptions { counted_motions: true },
    [DefaultBindings::ScreenNavigation],
);
assert!(setup.is_ok());
```

Pass `[]` for no additional groups or `KeymapOptions::default()` for no counts.
Counts reserve leading digits in Normal and Visual shortcuts.
Use `ScreenSetup::new` for a custom keymap.

In this draft editor the editor pane can receive focus only while a draft
exists. Set availability in `state` so shortcuts, clicks and the pane
chooser all see the same rule. Leave at least one usable pane on the
screen. Myr can resize a screen or move focus without calling `controls`.

```rust,ignore
impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        self.screens.focus.set_available(EDITOR, self.widgets.editor.active);
        (&mut self.ui, &mut self.screens)
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Message>> {
        self.ui.screen_controls(&mut self.screens, "Tasks", &mut self.widgets)
    }

    fn render(&mut self, frame: &mut Frame) {
        let header = [self.theme().line("Tasks", Role::Strong)];
        self.draw_screen(frame, &header, |app, context, actions, width| {
            let mode = app.screens.input.mode_label(context);
            if let Some(line) = app.ui.error_line(Some(mode)) {
                return line;
            }
            let local = [(Action::Accept, "open"), hints::FILTER, hints::HELP];
            let row = app.ui.standard_hints(context).unwrap_or(&local);
            actions.hint_line(app.theme(), width, mode, row)
        });
    }

    fn message(&mut self, message: Message) {
        self.apply(message);
    }

    fn on_quit(&mut self) {
        if self.dirty() {
            self.confirm_quit();
        } else {
            self.ui.finish();
        }
    }
}
```

*Implementation fragment. Import `myr::actions::hints` and `myr::keys::Action`.
The app supplies its widgets, draft state and confirmation dialog.
[Start a configured screen](configuration.md#start-a-configured-screen)
to get `ui` and `screens`. On confirmation, call `self.ui.finish()`.*

Open Help, then start filtering it. `standard_hints` switches from
`/ filter · Esc close` to `Enter apply filter · Esc cancel` with the default
bindings. Close Help to return to your local actions. Put the most useful
ones first so they fit on a narrow screen. See [shortcut hints](../reference/interaction.md#shortcut-hints)
to combine text search with your own actions.

`draw_screen` takes one row per header line and reserves the last row for
the footer. Pass `&[]` for no header. Resize the terminal until a pane no
longer fits. Myr puts guidance in the body and keeps the active float above it.
If a layout change moves focus, the footer gets the new pane's actions on
that same draw. See [custom screen layouts](../concepts/widgets-and-panes.md#share-the-rendering-loop)
to position a dialog or draw your own header.

If you override `focus_pane`, prepare the destination and then call
`self.try_focus_pane(id)`. It returns `Ok(false)` if the target cannot open.
Myr releases the widget borrow before calling your message handler. The
handler can navigate to another screen. The next event sees the new visit.

Use the same selector for [setup and reload](configuration.md#reload-a-configured-application),
input and drawing. Myr calls `draw_widgets` to draw the selected widget in each
visible pane, then the active float. It applies the configured title, border and focus.
With `WidgetRef::view`, shortcut discovery, input and drawing see the same
settings. Store selection, scroll position and other persistent state in the
app or visit so each view can borrow them.

To add a status or footer, implement `decorate` on your `PaneWidgets` type.
For example, this method adds a hint only to the editor.

```rust,ignore
fn decorate<'a>(&mut self, render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
    if render.id == EDITOR {
        pane.footer(Footer::new("Ctrl-s to save"))
    } else {
        pane
    }
}
```

*Method fragment. Import `Footer`, `Pane` and `PaneRender` from `myr::pane`.
Use a hint that matches your editor's bindings.*

Call `terminal::run(&mut app)` for [automatic setup and reload](configuration.md#reload-a-configured-application).
Myr supplies
`Application`, including the active theme, terminal size, widget input and
editor completion.
`draw_screen` calls `current_actions()` to refresh Help and Commands and supply
the same actions for your hints. Binding errors reach `set_error` and leave the screen drawable.
Omit `on_quit` for automatic exit on an unclaimed quit action. Use `on_action` for
your shortcuts and repeat counts. Return `false` to let Myr handle a standard
action. Commands with arguments reach `on_command` after the palette restores
its origin. A screen change in `focus_pane` consumes the original click.

For [visit history](../concepts/navigation.md#coordinate-configured-screens), return
`self.ui.visit_controls(&mut self.screens, "Directory", |_, state| state)`
when the visit state implements `PaneWidgets`. The selector can also build a
view from the route, current state and shared app widgets.
Myr can call `controls` and `select` several times during one input or draw.
Keep both cheap and repeatable. Load data and start work in response to a
message or action. Keep the owning visit active until any widget editor returns.

### Disable an action

Use `PaneWidgets::action_availability` when an action depends on the
current selection. This example keeps **New** available in an empty task
list and blocks **Edit** until the user has selected a task.

```rust,ignore
fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
    let empty = self.tasks.rows().current().is_none();
    move |context, action| match (context.pane, action) {
        (TASKS, Action::Custom("edit")) if empty => Availability::Unavailable,
        _ => Availability::Available,
    }
}
```

*Method fragment for a selector with a task table. Import `Availability`
from `myr::actions`, `Context` from `myr::focus` and `Action` from `myr::keys`.*

| Decision | Help, hints and command completion | Bound key |
| --- | --- | --- |
| `Available` (default) | Shown | Runs |
| `RequiresPane(id)` | Shown when the pane can open | Runs when available |
| `Hidden` | Omitted | Runs |
| `Unavailable` | Omitted | Consumed without running |

Myr checks the destination of `Action::FocusPane(id)`, Help and Commands
automatically. For a custom action that prepares a dialog before opening
it, return `Availability::RequiresPane(id)`. Myr checks layout membership,
focusability and live availability before the widget or host handles it.

Capture the few values you need by value. Myr can then borrow the widget to
resolve a key sequence and check the winning action before it reaches the
widget. A disabled binding still takes precedence over a host shortcut.

While Help or Commands is open, Myr refreshes its entries from the original
pane. When a command is accepted, Myr restores that pane and checks again,
even if the selection changed since the last draw. Validate domain data
when you act on it. Use `PaneWidgets::action_label` to change a description
without changing its shortcuts or command aliases.

### Show an application error

The footer above shows the latest error in place of shortcuts. Call
`self.set_error(Some("Draft retained".into()))` to report a problem and
`self.set_error(None)` to restore the hints. A new message replaces the old
one. Reading it, redrawing or changing panes leaves it in place.

- Use `self.ui.error_line(Some(mode))` for `NORMAL · Draft retained`.
- Use `self.ui.error_line(None)` for just the message. Both forms use
  `Role::Negative` from the current theme.
- Use `self.ui.error()` to get a copy of the message for a custom header.

Myr calls `set_error` for routing, drawing and configuration editor failures.
The default [reload handler](configuration.md#reload-a-configured-application)
reports rejected changes and clears the message on success. For a transient
message, clear it in `input_handled` before the next intent runs.

Override `ConfiguredApplication::set_error` to send messages to a diagnostics
pane instead. The override replaces session storage. Keep field validation
and per-pane load errors beside the content they describe.

### Route events yourself

For a custom `terminal::Application`, construct `PaneControls` directly
from your own state and the current terminal size.

1. Return `Some(self.controls().configuration())` from `Application::configuration`.
   This applies availability to the pane chooser too. A withheld pane leaves its
   grid slot empty. Keep at least one usable pane on the screen.
2. Call `self.controls().refresh()?` before drawing Help or Commands. The returned
   catalog also supplies footer hints. Use the same [availability rules](#disable-an-action)
   for discovery and dispatch.
3. Pass each `WidgetEvent` once to `self.controls().event(event, Instant::now())`.
   The widget gets first refusal. Myr handles accepted mouse focus changes,
   opens utilities and restores their origin before delivering a command.
4. Handle `PaneResult::Message` as widget intent and `Invocation(action, arguments)`
   as an app command with its arguments intact. For `Action(action, count)` use
   the same handler as `Application::action`. Check local decisions such as
   discarding edits first, then offer remaining actions to `controls().action(action)`.
   Redraw for `Handled`. Return `false` for `Ignored`.

Use `controls().open(id)` for an explicit focus change. It can open a pane
omitted by a responsive layout as a float. A pane withheld by `set_available`
stays out of navigation, clicks and the chooser until you enable it again.

## Dispatch to the retained widget

Implement `terminal::Application::input` to receive a `myr::event::WidgetEvent`.
Pass it directly to the dispatcher. Myr already filters key releases and
handles resize and terminal focus reports [separately](../reference/interaction.md#terminal-input).

```rust,ignore
let result = input.event(&mut panes, &mut focus, &mut widget, event, now)?;
match result {
    InputResult::Action(action, count) => app_action(action, count),
    InputResult::Message(message) => app_message(message),
    InputResult::Focus(id, mouse) => {
        if panes.open(id, layout, terminal_size, &mut focus) {
            dispatch(Event::Mouse(mouse));
        }
    }
    InputResult::Handled | InputResult::Ignored => {}
}
```

*Event-loop fragment: `panes` is a `PaneHost`, `focus` is the screen focus, and
`widget` is the currently focused widget. App handlers choose side effects and
whether changing focus accepts or preserves unfinished input.*

| Input or result | Behavior |
| --- | --- |
| Widget binding | Takes priority over a host binding with overlapping keys or sequence prefix |
| Unbound text key / paste | Reaches the widget |
| Enter in a text mode | Resolves to Accept; an explicit binding takes precedence |
| Pane mode | Uses host bindings and bypasses widget input |
| Escape | Widget cancels first; an unconsumed action can close its float |
| Mouse click in another pane | Returns `Focus` before sending the event to the wrong widget |
| Mouse outside the active focus scope | Ignored, including clicks behind a floating pane |
| Unhandled decoded action | Returns `Action` with its count for the application |

Widgets can still handle unbound raw keys. Declare shortcuts in `bindings` when
they should appear in help. Binding conflicts within the active widget are errors.

## Use the same bindings for help

Use the host focus and the same widget you pass to `event`:

```rust,ignore
let host = panes.focus(&focus).context();
let active = input.active_for(host, &widget)?;
let actions = active.actions(&app_actions);
help.update(actions.help("Focused pane", "Screen", "Application"));
commands.update_actions(actions.commands()?, theme);
```

*Integration fragment: `app_actions` is an `ActionCatalog` containing the actions
currently available in your app; `help` and `commands` are retained utility widgets.*

`active_for` resolves widget input mode and binding precedence just like dispatch.
Pane mode takes precedence over widget input mode. Use
`InputDispatcher::context_for(host, &widget)` when you only need the context.

`actions` combines effective shortcuts with application labels, aliases and
command metadata. Shadowed shortcuts stay out of help. A command can remain
available without a shortcut; definitions with shortcuts must match the current
context. Duplicate command names or aliases still fail `commands()` validation.

The dispatcher requests focus changes instead of choosing a widget from an app's
storage. Keep that selection in the app, alongside the meaning of its messages.
For heterogeneous widgets, `InputResult::map_message` maps their messages into an
application enum while preserving focus requests and unhandled actions.

## Include framework panes

For custom focus transitions or a command palette with route completion,
keep returning `ConfigView` from
`Application::configuration` for framework pane lifecycle. Use
`ConfigSession::input` to compose framework panes with your app widgets:

```rust,ignore
let result = session
    .input(&mut input, &mut panes, &mut focus)
    .event(event, now, |id| select_widget(id, &mut views))?;
```

*Integration fragment: `select_widget` returns a retained widget or a `WidgetRef`
that borrows your app's `views`. Handle `InputResult` as above.*

The selector runs only for an app-owned pane. Framework panes consume their own
input and return unhandled host actions without touching the app widget. Use this
path for actions returned by help or commands as well as direct widget events.
Mouse focus requests still return to your app so it can apply its focus policy.

| Method on `session.input(...)` | Use |
| --- | --- |
| `event(event, now, select_widget)` | Dispatch input and receive typed app messages, actions or focus requests |
| `active(select_widget)` | Discover the effective bindings for help and commands |
| `context(select_widget)` | Read the current mode and pane for your status bar |

For contextual help, compose the active bindings with your action metadata, then
include framework commands:

```rust,ignore
let active = session
    .input(&mut input, &mut panes, &mut focus)
    .active(|id| select_widget(id, &mut views))?;
let actions = session.actions(active.actions(&app_actions));
```

All three methods use the actual host focus and preserve Pane mode. Widget selection,
messages and domain effects stay in your app. The lower-level `InputDispatcher`
and `ConfigSession::event` / `active_input` APIs remain available for custom hosts.

### Keep risky commands searchable

The command dialog normally runs the selected result on Enter, even when the
query matches only its description. Require an exact name for commands that
could discard work.

```rust
use myr::{actions::ActionCatalog, commands::Command, keys::Action};

let mut actions = ActionCatalog::default();
actions.define(Command::quit().into());
actions.define(Command::force_quit().into());
actions.define(
    Command::new("discardDraft", "Discard this draft", Action::Custom("discardDraft"))
        .require_exact_name()
        .into(),
);
```

Try `:force` and press Enter. The palette stays open. Press Tab to complete
`forceQuit`, then Enter to send `Action::FORCE_QUIT`. The exact alias `:q!`
also works. The app decides how to handle that action. Route ordinary quit
requests through the [unsaved changes prompt](../reference/interaction.md#confirm-an-application-decision)
when the draft is dirty.

Exact names are case-sensitive. This check applies to the palette only.
Keep save checks on keyboard shortcuts and other ways to leave a draft.
`CommandDialog::set_exact_name_actions` can still protect additional actions
at runtime.

## Configure navigation

The library defaults to `shiftHjkl`. Hosts choose the initial route and focused
pane. The [starter form](../getting-started.md) uses a single pane and
`Program`. Add a dispatcher to move focus between multiple panes.

1. Give each embedded screen a grid. Use a [settings-only override](../layout.md#embedded-screens-and-overrides)
   to change `backToParent` on an existing screen. Set `navigationKeys` in `app`.
2. Return `ConfigView` from `Application::configuration`. It supplies both
   resolved settings to the dispatcher. Route widget events through
   `ConfigSession::input` and use its `active` snapshot for help.
3. Handle `Action::Parent` through the [screen catalog and router](../concepts/navigation.md#use-one-path-for-new-visits).
   Entering a pane or moving focus leaves screen history alone.

If you manage the dispatcher directly, pass the resolved profile and screen
policy to `input.configure_navigation` as in the example below. `event`
prepares the active widget automatically. If a setting changes between
events, call `prepare` before drawing or collecting bindings for help.

Use `input.mode_label(context)` for scope-aware status text. When drawing a selected
pane, keep its border focused and set `.active(context.mode != Mode::Pane)` on the
`Pane`; `Presentation.active` provides the same distinction to configured panes.
With `escapeEnter`, `Mode::Pane` represents **SCREEN · NORMAL**.

| Profile | Focus and keys | Escape in a fixed pane |
| --- | --- | --- |
| `hl` | Start in the widget. Use `h` for parent and `l` or Enter to activate. | Let the widget cancel first, then follow host policy. |
| `escapeEnter` | Select with `hjkl` or arrows. Enter or Space enters the pane. Use Enter inside to activate. | Cancel the active interaction first. Pane Normal returns to the screen. Screen Normal requests the parent. |
| `shiftHjkl` | Start in the widget. In Normal mode, Shift+H moves left, Shift+J down, Shift+K up and Shift+L right. | Request the parent if the widget ignores Escape in Normal mode. |

The last two profiles respect `backToParent`. An explicit screen binding can
claim Space. In a floating pane these profiles return an unconsumed Escape
to the host so it can protect unsaved work before calling `PaneHost::close`.
See the [full control reference](../reference/interaction.md#choose-navigation-keys).

<details>
<summary><strong>Try the three profiles with a keyboard trace</strong></summary>

In a Rust project with the [`layout-config` dependency](configuration.md#bind-typed-widget-settings),
save this as **`examples/navigation.rs`**. The host arranges four tables in
two rows. The first argument is a user override. The remaining arguments
simulate keys. Each line reports the resulting focus, mode and dispatch result.
This exercise prints requests without opening a TUI or navigating to another route.

```rust
use myr::{
    Widget,
    event::KeyCode::{Char, Enter, Esc},
    focus::{Focus, Kind, PaneId},
    interaction::{InputDispatcher, InputResult},
    keys::{Action, DefaultBindings, Keymap},
    layout::{self, PaneCatalog, PaneSpec},
    pane::PaneHost,
    picker::Item,
    render::{Rect, Size},
    table::{Column, Table, TableOptions, TableWidget},
    widget::Event,
};
use std::{collections::BTreeMap, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut tables = BTreeMap::new();
    let mut specs = Vec::new();
    for name in ["a", "b", "c", "d"] {
        let id = PaneId(name);
        specs.push(PaneSpec::new(id, Kind::Rows, Size::new(16, 4)));
        let column = Column::text("Name", |s: &String| s.clone().into()).unsortable();
        let table = Table::new(vec![column], vec![(1, name.to_owned())], None)?;
        let mut widget = TableWidget::from_items(table, vec![Item::new(1, name, "")])?;
        widget.configure(&TableOptions {
            activate: true,
            ..Default::default()
        });
        tables.insert(id, widget);
    }
    let app = layout::parse("app.myr", "screen home [a b\nc d]")?
        .application(&PaneCatalog::new(specs)?)?;
    let mut args = std::env::args().skip(1);
    let user = layout::parse("ui.myr", &args.next().unwrap_or_default())?;
    let config = app.resolve(&user.overrides)?;
    let screen = config.screen("home").ok_or("Missing home")?;
    let mut focus = Focus::new(screen.layout().panes(), PaneId("a"))?;
    let mut host = PaneHost::<()>::default();
    let area = Rect::new(0, 0, 80, 24);
    host.arrange(screen.layout(), area.as_size(), area, &mut focus)?;
    let keys = Keymap::default().with_defaults([
        DefaultBindings::Common,
        DefaultBindings::ScreenNavigation,
    ])?;
    let mut input = InputDispatcher::new(keys);
    let profile = config.app().navigation_keys.value;
    input.configure_navigation(profile, screen.back_to_parent().value, &mut focus);

    for key in args {
        let code = match key.as_str() {
            "Enter" => Enter,
            "Esc" => Esc,
            "Space" => Char(' '),
            _ => Char(key.parse()?),
        };
        let table = tables.get_mut(&focus.context().pane).ok_or("Missing table")?;
        let event = Event::Key(code.into());
        let result = input.event(&mut host, &mut focus, table, event, Instant::now())?;
        let pane = focus.context().pane;
        let context = InputDispatcher::context_for(focus.context(), &tables[&pane]);
        println!("{key} {} {} {result:?}", pane.0, input.mode_label(context));
        if matches!(result, InputResult::Action(Action::QUIT, _)) {
            break;
        }
    }
    Ok(())
}
```

```sh
cargo run --example navigation -- "" L J H K Esc q
cargo run --example navigation -- "app { navigationKeys: 'escapeEnter' }" l Enter Enter / q Esc Esc h Space Esc Esc q
cargo run --example navigation -- "app { navigationKeys: 'hl' }" h l q
```

- **Default** — focus visits `b`, `d`, `c`, `a` in **PANE · NORMAL**.
  Escape requests the parent directly.
- **Screen first** — `l` selects `b`. The first Enter enters it and the second
  activates its row. After `/`, `q` is filter text. Escape cancels the filter,
  then leaves the pane. `h` selects `a` and Space enters it. Two more Escapes
  return to the screen and request its parent. The final `q` quits the host.
- **Parent and open** — `h` returns `Parent`. `l` activates the row, producing `Message(1)`.

</details>

`ConfigSession::actions` includes `:navigationKeys`. With `UtilityPanes`, use
`complete_utility` to restore focus and forward the command. For a custom
palette, pass arguments to `session.invoke(action, arguments)?` and use
`session.action(action)` for the bare toggle. With `ConfigRuntime`, poll for
the candidate, validate it and publish it. A saved file alone does not update
the active dispatcher. [`:go` and its `:goto` alias](../concepts/navigation.md#use-one-path-for-new-visits)
require a host that supplies destinations.

## Custom table controls

Use `TableWidget` for the complete table presentation. When an app combines table
controls with report-specific controls, keep a `TableSession` and reuse the same
policy through `TableOptions`. Call these methods on your `options` value.

- `bindings(&session, pane)` returns the active bindings for dispatch, help
  and commands.
- `hints(&session)` returns filter and sort labels for the app's control row.
- `event(&mut session, event, now)` handles row and filter actions and
  ignores disabled actions.

`options.event` ignores `Action::Sort`. Use
`SortPicker::new(pane, title, &session)` to build the chooser with the current
order selected. The host opens it in its normal pane or overlay.
`SortPicker::into_parts` provides a `ChoiceDialog` and `SortSelection`.
Route the dialog normally, then pass its accepted index to
`selection.apply(&mut session, index)`. This rejects stale choices after a
schema change and preserves the query and marked rows.

Filter input placement remains independent: use `InputArea` with pane or screen
scope. Custom controls own their hit rectangles. Application filters still query
app-owned data through `Filtering::Application`; Myr does not fetch records.
