# Route input through the active widget

[Documentation](../guide.md) / [Widgets and panes](../concepts/widgets-and-panes.md) / Input routing

Use `InputDispatcher` when widgets and application shortcuts share one event loop.
It reuses `Keys`, `Keymap` and `PaneHost`; it does not own the app's widgets or data.

## Set up once

```rust
use myr::{interaction::InputDispatcher, keys::Keymap};
let mut input = InputDispatcher::new(Keymap::new(Keymap::standard()).unwrap());
```

Supply your own validated keymap to expose only the host actions your app handles.
Use `set_keymap` when those bindings change; it cancels pending key sequences.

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
