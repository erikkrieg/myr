# Route input through the active widget

[Documentation](../guide.md) / [Widgets and panes](../concepts/widgets-and-panes.md) / Input routing

Use `InputDispatcher` when widgets and application shortcuts share one event loop.
It reuses `Keys`, `Keymap` and `PaneHost`; it does not own the app's widgets or data.

## Set up once

```rust
use myr::{interaction::InputDispatcher, keys::{DefaultBindings, Keymap}};

let bindings = Keymap::defaults([
    DefaultBindings::Common,
    DefaultBindings::PaneNavigation,
]);
let mut input = InputDispatcher::new(Keymap::new(bindings).unwrap());
```

Select the host interactions your app handles, then append application bindings
before calling `Keymap::new`. Conflicting keys still fail validation.
Use `set_keymap` when those bindings change; it cancels pending key sequences.

| Default set | Included interaction |
| --- | --- |
| `Common` | `:` commands, `?` help in Normal and Pane modes, Escape |
| `PaneNavigation` | `p` enters Pane mode; directional keys and `w` navigate; Enter/Escape/`p` finish; Tab/Shift-Tab cycle panes |
| `ScreenNavigation` | `h` opens the parent screen or closes a floating pane |
| `Rows`, `List`, `Input`, `Preview`, `Button` | Existing defaults scoped to that widget kind |

Retained widgets supply their own bindings to the dispatcher. Leave widget-kind
sets out of the host keymap when using these widgets, so disabled table controls
and unsupported actions stay out of help and commands. The widget-kind sets are
available for hosts composing lower-level controls. `Keymap::standard()` continues
to return every set. Repeating or reordering sets does not duplicate bindings.

## Dispatch to the retained widget

```rust,ignore
let result = input.event(&mut panes, &mut focus, &mut widget, event, now)?;
match result {
    InputResult::Action(action, count) => app_action(action, count),
    InputResult::Message(message) => app_message(message),
    InputResult::Focus(id, mouse) => {
        // Select the target's retained widget and dispatch this mouse event again.
        focus_pane(id);
        dispatch(Event::Mouse(mouse));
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

With `layout-config`, keep returning `ConfigView` from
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

## Configure navigation

`ConfigView` supplies the app's `navigationKeys` and the current screen's
`backToParent` policy to the dispatcher. `ConfigSession::input` applies pending
changes only at a safe interaction boundary. Keep using its `active` snapshot for
help so the displayed keys match the selected profile.

Without configured composition, call
`input.configure_navigation(NavigationKeys::EscapeEnter, back_to_parent, &mut focus)`.
`event` prepares the active widget automatically; call `prepare` before drawing or
building discovery when a setting changed without an input event.

Use `input.mode_label(context)` for scope-aware status text. When drawing a selected
pane, keep its border focused and set `.active(context.mode != Mode::Pane)` on the
`Pane`; `Presentation.active` provides the same distinction to configured panes.
The internal `Mode::Pane` represents **SCREEN · NORMAL** in this profile.

An unconsumed Escape from a floating widget returns `InputResult::Action` so the
app can guard unsaved work before calling `PaneHost::close`. Fixed-pane Escape
moves to screen navigation without closing the widget. Screen-level parent
requests are ordinary `Action::Parent` values, not automatic router operations.

`ConfigSession::actions` includes `:navigationKeys`. Forward argument-bearing
framework invocations through `session.invoke(action, arguments)?` before app
command handling; the no-argument toggle uses the existing `session.action` path.
`ConfigRuntime::poll` returns the resulting candidate for host validation and
publication, and reports save errors. Users can always switch by editing their
`.myr` file instead.

## Custom table controls

Use `TableWidget` for the complete table presentation. When an app combines table
controls with report-specific controls, keep a `TableSession` and reuse the same
policy through `TableOptions`:

| Method | Use |
| --- | --- |
| `options.bindings(&session, pane)` | Active bindings for dispatch, help and commands |
| `options.hints(&session)` | Filter and sort labels for the app's control row |
| `options.event(&mut session, event, now)` | Row/filter actions with disabled actions suppressed |
| `SortPicker::new(pane, title, &session)` | Sort choices with the current order selected |

`Action::Sort` is returned as ignored by `options.event`; the host opens the
picker in its normal pane or overlay. `SortPicker::into_parts` provides a
`ChoiceDialog` and `SortSelection`. Route the dialog normally, then pass its
accepted index to `selection.apply(&mut session, index)`. This rejects stale
choices after a schema change and preserves the query and marked rows.

Filter input placement remains independent: use `InputArea` with pane or screen
scope. Custom controls own their hit rectangles. Application filters still query
app-owned data through `Filtering::Application`; Myr does not fetch records.
