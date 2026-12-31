# Keyboard, mouse, and forms

[Documentation](../guide.md) / Reference / Interaction

<details>
<summary>Table of contents</summary>

- [Application controls](#application-controls)
- [Terminal input](#terminal-input)
- [Know which mode receives the key](#know-which-mode-receives-the-key)
- [Choose navigation keys](#choose-navigation-keys)
- [Describe actions once](#describe-actions-once)
  - [Inspect a running screen](#inspect-a-running-screen)
  - [Shortcut hints](#shortcut-hints)
  - [Override a default in one context](#override-a-default-in-one-context)
- [Place input where it belongs](#place-input-where-it-belongs)
- [Mouse and scrolling](#mouse-and-scrolling)
  - [Copy pane text](#copy-pane-text)
  - [Copy original content](#copy-original-content)
  - [Captured drags](#captured-drags)
  - [Rows and scrolling](#rows-and-scrolling)
  - [Search a text view](#search-a-text-view)
  - [Selection notifications](#selection-notifications)
  - [Action buttons inside a pane](#action-buttons-inside-a-pane)
  - [Confirm an application decision](#confirm-an-application-decision)
- [Forms](#forms)
  - [Adjust values in place](#adjust-values-in-place)
  - [Prepare a form submission](#prepare-a-form-submission)
  - [Edit forms as JSON](#edit-forms-as-json)
  - [Fields that open an application selector](#fields-that-open-an-application-selector)
- [Selection and files](#selection-and-files)
- [Period picker](#period-picker)
- [Batch form drafts](#batch-form-drafts)

</details>

A key, command or click can trigger the same [action](#describe-actions-once).
The focused widget handles it first. Your app interprets any resulting message.

## Application controls

`terminal::Program` can run a display with just a draw method.

```rust
use myr::{render::{Frame, Paragraph}, terminal::Program};

struct Hello;

impl Program for Hello {
    fn draw(&mut self, frame: &mut Frame) {
        frame.render_widget(Paragraph::new("Hello, Myr!"), frame.area());
    }
}

fn main() -> std::io::Result<()> {
    Hello.run()
}
```

- `q` requests an exit in Normal and Pane modes. Ctrl-C requests one in any mode.
- Implement `mode()` for a text input or selection. `update` receives unbound keys,
  paste and mapped actions. If a form submits `SaveClose`, return that action
  only after the save succeeds.
- Override `quit_requested()` to guard every exit. Return `false` to stay open
  while a write finishes or to show a confirmation.
- Use `run_with(Keymap::application(bindings)?)` to override individual keys.
  `run_with(Keymap::new(bindings)?)` uses only your explicit bindings.

For a multi-pane host, `InputDispatcher::default()` returns `Action::QUIT`
to the application. With [configured defaults](../recipes/input-routing.md#use-the-configured-defaults),
this calls `ConfiguredApplication::on_quit`. Its default requests exit.
Override it to defer exit and call `AppSession::finish` after confirmation.
The [starter form](../getting-started.md) also recognizes
`:q` and `:quit`. A host that provides its own command prompt can register
`Command::quit()`. See [input routing](../recipes/input-routing.md).

## Terminal input

A [configured application](../recipes/input-routing.md#use-the-configured-defaults)
routes input to the active widget automatically. Override `on_input` only
to intercept an event or run work around `self.widget_event(event)`.
With `terminal::Application`, implement `input` and return `true` to redraw.

| Event or setting | `ConfiguredApplication` | `Application` |
| --- | --- | --- |
| Key press or repeat, paste, mouse | `on_input` | `input` |
| Resize in cells | `on_resize` | `resized` |
| Request mouse events | `tracking` | `mouse_tracking` |
| Request terminal focus events | `report_terminal_focus` | `focus_reporting` |
| Gain or lose terminal focus | `on_terminal_focus` | `terminal_focus_changed` |

Both handlers receive `myr::event::WidgetEvent` for ordinary input.
Key releases are ignored by default. A resize requests a redraw.

Terminal focus tracks the tab or window in terminals that support reports.
Pane changes inside the app don't trigger it. By default only `Drag` and
`Motion` request reports so Myr can cancel gestures on focus loss.
To pause an animation when the tab loses focus, request reports with any
mouse mode and return `true` from the focus callback when the view changes.

For layout, use `frame.area()` during drawing. For pixel graphics, call
`terminal::cell_size()` at startup and after a resize. It returns fractional
`width` and `height` in pixels and provides `height_over_width()` for aspect
correction. Choose an app-specific fallback for `None` when the query fails
or any dimension is zero. If you already have a `terminal::window_size()`
measurement, pass it to `terminal::CellSize::from_window`.

Override `Application::event` to receive raw `myr::event::Event` values,
including key releases. This replaces the callbacks above. A raw handler
can call `WidgetEvent::from_terminal(event)` to convert just the input
reports. Framework panes still handle their own events first.

## Know which mode receives the key

The default `shiftHjkl` profile starts in the focused widget.

| Mode | `h` / `j` / `k` / `l` | Shift+H/J/K/L | Escape |
| --- | --- | --- | --- |
| Normal | Move inside the widget where supported | Move focus between panes | Cancel locally first, then request the parent |
| Pane (screen navigation) | Move focus | Move focus | Request the parent when enabled |
| Text input | Type lowercase letters | Type uppercase letters | Finish or cancel input |

Enter activates the current item in Normal mode. A widget keeps its draft
when focus moves. `Ctrl-w` deletes a word while typing.

The keymap is also the source for contextual help and delayed sequence hints.
`Binding::group` assigns custom actions to task groups. A displayed hint must
correspond to an available action.

<details>
<summary><strong>Counts, kinds, and command scope</strong></summary>

- `KeymapOptions::counted_motions` is off by default. Enabling it reserves bare
  numeric Normal/Visual keys, including numeric pane shortcuts. Use
  `Keymap::application_with_options(bindings, options)` to keep the shared
  application controls when enabling counts.
- `Kind::Rows` supports marks/ranges; `Kind::List` is single-select;
  `Kind::Display` can focus without row/open actions.
- Set `focusable: false` on a pane for summaries that should not take focus.
  It still renders in the grid; Tab, directional navigation, mouse hit testing
  and `:panes` skip it. User `.myr` overrides can enable it again.
  Focus scopes need at least one focusable target; a disabled initial target
  falls back to the first enabled target.
- `Binding::command_scope` is separate from the context where a keybinding is active.
  Pane-specific bindings do not automatically become pane commands.
- `Binding::command("editScreen")` supplies a command name independently of its description.

</details>

## Choose navigation keys

By default, Shift+H moves left, Shift+J down, Shift+K up and Shift+L right.
In Normal mode, an app can assign lowercase `h` and `l` to a specific pane
by calling `Binding::pane` or setting the `pane` field on a `Shortcut`.
For example, bind `l` to `Action::Accept` to open a row in one table.
Other panes keep their own controls. An active widget shortcut still
takes precedence.

The `navigationKeys` app setting selects a different profile.
This **user override** enables two-step navigation on an existing `home` screen.

```text
app { navigationKeys: 'escapeEnter' }
screen home { backToParent: false }
```

In an embedded definition, put `backToParent` on the existing screen declaration
and keep its grid. With `escapeEnter`, screen and pane focus work as follows.

| Key | SCREEN · NORMAL | PANE · NORMAL |
| --- | --- | --- |
| `h` / `j` / `k` / `l` | Select a pane by direction. Arrow keys also work. | Move within the widget where supported. |
| Enter | Enter the selected pane. | Activate the current item or field. |
| Escape | Request the logical parent if enabled. | Leave a fixed pane or request dismissal of a float. |

In **INSERT**, **FILTER**, **VISUAL** or **COMMAND** mode, the active pane's
widget handles `h`, `j`, `k` and `l` according to its input rules. The widget
decides what Enter accepts. Escape exits that interaction first.

In screen mode, Space also enters the selected pane unless it has an explicit screen binding.
Entering a pane leaves its current item untouched. Leaving a fixed pane
keeps its draft, marks, filter and scroll position. A selected pane has a double
border and, in color, a tinted background. Entering restores the ordinary frame
and activates the widget cursor. A press enters the selected pane directly.
For another pane, [handle the focus request](#mouse-and-scrolling) first.
Captured drags stay with their widget.
Floating dialogs enter directly and return to the originating screen/pane scope.

Inside a widget, `h` and `l` mean local left/right movement where the widget supports
it. They never fall back to parent/open in this profile. Explicit widget bindings
are retained, and text modes still type the characters.

`backToParent` is a **screen setting**, default `true`. Set it to `false` for a root
screen or workspace where Escape should stop at screen navigation. Myr emits
`Action::Parent`; the app resolves the destination and protects unsaved work.
Changing pane scope does not add a history entry.

Use `:navigationKeys hl` for `h` to request the parent with the
`ScreenNavigation` bindings and `l` to activate in Normal mode.
This profile leaves Escape policy to the host after local
cancellation. Use `:navigationKeys shiftHjkl` to restore the default.
With no argument, `:navigationKeys` switches from `hl` to `escapeEnter` and
from either other profile to `hl`. Only this setting is saved in the configured
user file. Without a user path, it lasts for this session. Live changes wait until text
entry, visual selection, a floating dialog, or a pointer gesture has finished.

For app integration, see [input routing](../recipes/input-routing.md#configure-navigation).

## Describe actions once

`ActionDefinition` supplies the label, help scope, shortcut sequences and optional
command name/aliases/argument support. Build an `ActionCatalog` from the actions
available in the current context, then derive its `bindings()`, `commands()` and
`help(pane_title, screen_title, application_title)`.

```rust
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    keys::{Action, CommandScope, Key},
};

let actions = ActionCatalog::new(vec![
    ActionDefinition::new(Action::Custom("archive"), "Archive selected record")
        .scope(CommandScope::Pane)
        .shortcut(Shortcut::new(vec![Key::char('a')]))
        .command("archive"),
]);
let commands = actions.commands()?;
```

Use `ActionDefinition::from(binding)` to reuse an existing keybinding.

| Goal | API |
| --- | --- |
| Aliases or arguments | Convert a `Command` built with `aliases` or `with_arguments` |
| Require the full name or alias in the palette | [`Command::require_exact_name` or `Binding::require_exact_name`](../recipes/input-routing.md#keep-risky-commands-searchable) |
| Change a label or scope at runtime | `ActionCatalog::define` replaces metadata and keeps existing shortcuts |
| Keys only | Leave `command` as `None` |
| Command only | Leave `shortcuts` empty |

Availability stays in application Rust code: filter the snapshot before generating
any of the three views. Shortcut modes/pane/kind control key dispatch; command scope
controls where help appears. Validate derived bindings with `Keymap::new` and
commands with `commands()`. Destinations remain in `ScreenCatalog` and `:go`
completion; they need no individual action definitions.

### Inspect a running screen

Run a configured app with `MYR_INSPECT=1 cargo run`. The inspector shows
the screen, active pane, dimensions, hidden panes and effective actions.
Change focus or resize the terminal to see what changed. It uses pane IDs
and action names and leaves the focused widget in control of the keyboard.

- `:inspect 2` shows the second page. `:inspect 1` returns to the first.
- `:inspect` toggles the panel. Click × to close it.
- An app's own command keeps its name. Look for `:myrInspect` or
  `:myrInspector` in Commands if `:inspect` is already taken.

The panel and its commands are absent unless you enable the environment variable.

### Shortcut hints

`App` suggests shortcuts from the active widget's actions. For the same
behavior in a custom footer, pass `&actions.contextual_hints()` to
`actions.hint_line`. Supply your own ordered list when the next step
depends on application state.

Use `hint_key(action)` on the effective catalog returned by
[`current_actions()`](../recipes/input-routing.md#use-the-configured-defaults).
It prefers Enter for acceptance and entering a pane, `j/k` for form navigation,
and Space for other actions. Otherwise it uses the first active key sequence. For a command-only
action it uses the current Commands shortcut followed by the command name.
Without a way to invoke the action, it returns `None`.

`hint_line(theme, width, prefix, hints)` accepts ordered `(Action, label)`
pairs. It preserves the prefix and skips unavailable or oversized hints.
Later hints can still fit. Give adjacent actions the same nonempty label
to group their active keys, as in `j/k move`. Width is measured in
terminal columns.

With `layout-config`, pass the context from [`draw_screen`](../recipes/input-routing.md#use-the-configured-defaults)
to `AppSession::standard_hints`. It returns a slice for screen navigation,
Commands, Help, the pane and theme pickers, and active filters and searches.
A prompt takes priority over its pane. Other contexts return `None`, so
you can supply actions for the current task.

The `actions::hints` module works with any `ActionCatalog`. Use single
entries such as `HELP`, `COMMANDS`, `FILTER` and `SORT` alongside your own
labels. Use `hint_groups` for several slices in one row. Each slice groups
its own adjacent labels and all slices share the available width.

This example uses a catalog with two shortcuts to show how remapping
changes the row. In a configured app, use the catalog from `draw_screen`.

```rust
use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut, hints},
    keys::{Action, Key},
    text::search,
    theme::Theme,
};

let actions = ActionCatalog::new(vec![
    ActionDefinition::new(search::NEXT, "Next match")
        .shortcut(Shortcut::new(vec![Key::char(']')])),
    ActionDefinition::new(Action::Yank, "Copy contents")
        .shortcut(Shortcut::new(vec![Key::char('y')])),
]);
let local = [hints::HELP, (Action::Yank, "copy contents")];
let groups = [hints::TEXT_SEARCH, &local];
let row = actions.hint_groups(Theme::new(false), 60, "Preview", &groups);
assert_eq!(row.to_string(), "Preview · ] next · y copy contents");
```

On a [searchable text view](#search-a-text-view), the default hints include
`? backward` and `F1 help` when space permits. The catalog resolves both
keys. Adding a hint never registers a shortcut.

### Override a default in one context

Build the explicit bindings first, then add default sets with `with_defaults`:

```rust
use myr::{
    focus::{Mode, PaneId},
    keys::{Action, Binding, DefaultBindings, Key, Keymap},
};

let map = Keymap::new(vec![
    Binding::new(vec![Key::char('h')], Action::Custom("previousPage"), "Previous page")
        .pane(PaneId("page"))
        .modes(&[Mode::Pane]),
])?.with_defaults([
    DefaultBindings::Common,
    DefaultBindings::PaneNavigation,
    DefaultBindings::ScreenNavigation,
])?;
```

Here `h` turns a page in the `page` pane's screen-navigation mode. Elsewhere, its
default meaning is preserved. A binding can also restrict its widget `kind`.

| Collision | Result |
| --- | --- |
| Explicit binding versus default | Explicit binding wins within its pane/kind/mode scope |
| Key sequence versus its prefix | Hide the conflicting default sequence in that scope |
| Two explicit bindings | Reject overlapping keys or prefixes |
| Active widget versus host | The widget keeps precedence |

Dispatch, help and command discovery use the same effective bindings. Command
name conflicts remain errors when both commands would be available. For strict
conflict checking against defaults too, continue concatenating `Keymap::defaults`
with app bindings and validating the combined list with `Keymap::new`.

## Place input where it belongs

| Presentation | Effect |
| --- | --- |
| Reserved | Leave a row for input even while inactive |
| Bottom border | Replace part of the pane's bottom edge; retain both corners |
| Bottom overlay | Cover the bottom of the content temporarily |
| Floating overlay | Present input on a separate floating surface |

`InputConfig` resolves pane → screen → app-default placement. Use
`placement_for_pane` when opening input and `regions_for` during layout.
Register outer/content rectangles with `InputRegions::bordered_pane_content`
(or `pane_content` without a border). Register nested form field IDs against the form pane.

`InputLine` draws the prompt; `PickerView` places completions above it within the
pane bounds. Bottom-border placement falls back to a reserved row for a borderless
pane or screen. Overlays clear their own surface and restore underlying content on close.

> [!TIP]
> For border input, pass the **whole pane rectangle** to `render_on_border`; it
> excludes the corners. `InputLine::render` instead expects already-safe input bounds.

## Mouse and scrolling

Choose the reports with [`tracking` or `mouse_tracking`](#terminal-input).
Configured apps default to `Buttons`. A custom `Application` defaults to
`Disabled` unless `capture_mouse` returns `true` or you override `mouse_tracking`.

| `MouseTracking` | Reports |
| --- | --- |
| `Disabled` | No mouse events by default |
| `Buttons` | Button press/release and wheel events |
| `Drag` | `Buttons` plus motion with a button held |
| `Motion` | `Drag` plus movement with no button held, needed for hover |

Myr requests reports on startup and again after a suspended command returns.
Cleanup disables them on normal, signal and panic exits.

Configured apps handle focus changes and forward the press to the new target.
If you call `InputDispatcher::event` directly, handle `Focus` yourself.
The table assumes Normal mode without a captured gesture or widget overlay.

| Input | Routing and table behavior |
| --- | --- |
| Button press in another focusable pane | Returns `InputResult::Focus(id, mouse)`. If the host accepts, change focus and dispatch the same press once to the new widget. |
| Left press on a focused `TableWidget` body row | Selects the row. Immediate activation requires [two options](#selection-notifications). |
| Move over a focused table | The cursor stays put unless hover selection is enabled. |
| Unmodified vertical wheel over the focused table body | Scrolls by up to three rows and keeps the cursor in view. |
| Wheel or motion over another pane | Returns `InputResult::Ignored`. The host can leave it alone or route scrolling explicitly. |
| Press outside the active scope or on a non-focusable pane | Ignored. Keyboard focus stays put. |

See [Route pointer input between two tables](../recipes/pointer-tables.md)
for a working focus policy and the difference between preview and activation.

### Copy pane text

| Action | Copies |
| --- | --- |
| `y` in Normal or Visual mode | The focused widget's text |
| `y` with table marks or a visual range | Selected rows, including hidden marks |
| `y` with no table selection | The focused row |

Tables support marks and visual selection by default, even without bulk actions.
An app can explicitly disable them with `TableOptions::multi_select: false`.

Table cells are tab-separated, with full formatted values and no border, padding,
header or footer. [Hidden marks](tables.md#use-stable-row-identities) follow the
visible selection. Text views copy all their lines, including text outside the viewport.

Copying does not move the cursor or clear table marks. Mouse selection remains
owned by the terminal; it cannot constrain selection to Myr pane boundaries.

A composite widget supplies two independent answers. Forward both from the
child that owns the selection, as [`ActionPanel` does](../../src/button/actions.rs).

| Widget method | `None` | `Some` |
| --- | --- | --- |
| `copy_text()` | Copy the captured pane interior | Copy the full string |
| `copy_regions()` | Highlight all text in the pane interior | Highlight text only in the given regions |

An empty string leaves the clipboard unchanged. For `copy_regions()`, use
rectangles from the last render in terminal coordinates. An empty vector
suppresses the flash.

The runner clips the rectangles to the pane interior and highlights text for
up to 120 ms. Hidden selections can supply text with no visible rectangles.

Configured apps get `y` and `:yank` automatically. Commands copy from the
restored origin. In Normal and Visual modes a binding starting with `y`
conflicts with copy. Insert, Filter and Command modes keep `y` as text.
Pane mode doesn't copy.

<details>
<summary>Copying in a custom event loop</summary>

With `Application::configuration` and `terminal::run`, the runner copies
on the next draw. `Pane::with_widget(...).draw(...)` supplies current
content and mode. Directly drawn panes use the border-free interior and
the host focus mode.

When calling `terminal::dispatch` yourself, follow a changed event with
`terminal::draw` before handling more input or background work. Drain
`InputDispatcher::clipboard().take_copy()` after dispatch and drawing.
Myr requests rich content only on copy.

</details>

> [!NOTE]
> Default pane copies use OSC 52, so the terminal or multiplexer must allow it.
> In Zellij, a configured `copy_command` can supply a system clipboard backend.
> See [Zellij's clipboard options](https://zellij.dev/documentation/options.html).

### Copy original content

For a preview that shows only part of a file, call
`input.delegate_yank([PREVIEW])` on the screen's `InputDispatcher` at setup.
Both **y** and `:yank` now send `Action::Yank` to the host for that pane.
Other panes keep their usual behavior. For a table, `Rows::copy_targets()`
returns the selected IDs, including hidden marks, or the focused ID.

Handle the action by preparing the original content and calling
`input.clipboard().write(PREVIEW, Content::Jpeg(bytes), None)` with
`myr::clipboard::Content`. Pass the widget's `copy_regions()` instead of
`None` to flash selected rows. If loading takes time, do it off the input
loop and discard superseded results. Report errors to the user.

Enable Myr's optional `native-clipboard` feature for local macOS pasteboard
writes. It works independently of Kitty graphics. `Content::Text` carries
UTF-8 text. `Png`, `Jpeg`, `Gif` and `WebP` carry the complete encoded file,
including embedded metadata. The host is responsible for validating the data.
Myr never needs to read the user's clipboard.

Without the feature, on other platforms, in detected SSH sessions or with
`MYR_NATIVE_CLIPBOARD=0`, `write` queues text for OSC 52 and returns
`Unsupported` for images. It never substitutes a preview caption.

### Captured drags

A custom widget opts in with `Widget::captures_pointer(button)`. Capture starts
only when that widget handles the press or returns a message. The dispatcher
then delivers matching drag and release events to it, including coordinates
outside its pane. A different button's release cannot end the capture. Release
clears capture before delivery. `WidgetRef`, borrowed widgets and `#[derive(Widget)]`
forward the opt-in.

In a configured app, Myr clears capture, delivers
`widget::Event::PointerCancelled(button)` to the retained widget and
passes its message to the app. If you implement `Application` directly
with `Application::configuration`, forward that event and handle its
message in `pointer_cancelled(pane, button)`.

| Interruption | Behavior |
| --- | --- |
| Key press, paste or a new mouse press | Cancel before dispatching the new input |
| Resize or terminal focus loss | Cancel the current gesture |
| Focus/mode change, hidden/disabled pane or a different floating scope | Cancel before further input or rendering; also checked after ticks |
| Editor/terminal suspension or normal/signal exit | Cancel before leaving the terminal session |

The app decides whether cancellation commits or abandons its partial stroke.
Myr does not own document edits or undo history. Drag/release events without a
matching captured press are ignored for buttons that opt into capture.

Before replacing retained widgets or changing routes outside the runner, call
`ConfiguredInput::cancel_pointer(now, selector)` while the old widget is still
available; handle its returned `Outcome` normally. Lower-level integrations can
use `InputDispatcher::take_pointer_capture` and deliver cancellation themselves.
Resetting a key sequence does not silently discard pointer capture.

### Rows and scrolling

`Rows::row_at` returns stable IDs from the table's current hit areas. Headers, totals,
scrollbars, and empty space never identify a row. Refresh hit areas each render;
clear stale geometry before arranging a new or too-small layout.

For visible click feedback, use `DelayedActivation<T>`. Select the row now
and open it in `on_tick` or `tick` only if pane and row still match. Cancel
on other input or replace on another click. The playground waits 200 ms.
Enter still opens immediately.

`scroll::wheel_delta` only decodes unmodified vertical wheel events. For custom
wheel routing, use `host.focus(&focus).target_at(position)` to respect the active
floating scope. `Rows::scroll` keeps its cursor visible. Textarea scrolling
preserves the caret and draft. `Form::scroll_at` scrolls a nested control first.

`TextView` supplies `j`/`k`, arrows, `gg`/`G`, and `Ctrl-u`/`Ctrl-d` through
`Widget`. Counted scrolling works when enabled in the host keymap. Pane mode
retains navigation precedence.

`ScrollState` / `ScrollMetrics` reserve a gutter for a non-draggable overflow marker.
Use `render_text` for wrapped text. Footers remain fixed, and the marker disappears
when all content fits.

### Search a text view

`TextView::new` and `TextView::semantic` include search by default. Pass the
view to `PaneControls` or `InputDispatcher` and keep one `ScrollState` per
document. The same state keeps the search across redraws. Start with a fresh
`ScrollState` when switching documents.

| Key | Effect in a searchable text view |
| --- | --- |
| `/` or `?` | Start a forward or backward search. Matches update as you type. |
| `Enter` | Keep the query. An empty prompt repeats the previous query in the chosen direction. |
| `n` or `N` | Jump in the search direction or the opposite direction. Both wrap around. |
| `Esc` | While typing, restore the previous query and scroll position. After accepting, clear the highlights. |
| `F1` | Request contextual Help. |

Search matches literal text within a line, including across styled spans.
Lowercase queries ignore case. An uppercase letter makes the whole query
case-sensitive. Jumps center the match when space allows. With counted
motions enabled, `3n` advances three matches. The [search display](../ui-styling.md#text-help-and-diagnostics)
leaves the copied text unchanged.

Use `SemanticLine::without_search()` on generated notices. Empty views and
views with all lines excluded leave the search keys available to the host.
For custom wrappers, delegate `bindings`, `context`, `event` and `render`
to the view. The standalone `myr::text::bindings(pane)` helper supplies
scrolling only. The constants in `myr::text::search` identify the four
search actions for custom hints.

### Selection notifications

Use `TableWidget::with_selection_events()` when another view follows the cursor.
Its `SelectionEvent::Changed(Option<Id>)` reports keyboard, pointer and filter
changes; `None` clears a preview when no rows match. `Activated(Id)` reports
acceptance separately. Changing rows programmatically does not emit an input event.

The wrapper retains the table's `session` and configuration. In Normal mode
with no editor open, the following options control body-row interactions.

| Input | Required options |
| --- | --- |
| Enter | Enable row activation with `TableOptions { activate: true, ..Default::default() }` |
| Left press | Click activation requires both `activate` and `with_click_activation(true)` |
| Hover | Select with `MouseTracking::Motion` and `with_hover_selection(true)` |

All three table options default to false. An activating press selects the row
and emits just `Activated(id)`, even if the cursor moved. Hover emits
`Changed(Some(id))` only when the ID changes. Filtering and the sort picker
keep ownership of input while open.

### Action buttons inside a pane

Wrap a widget with `button::ActionPanel::new(content, buttons)`. Each `ActionButton`
has a label, an `Action`, and an optional `.shortcut(Key)`. Use `.icon(ButtonIcon::Add)`
or `.icon(ButtonIcon::Edit)` to mark common actions. The panel wraps buttons
at terminal-cell boundaries and keeps the selected button visible in short panes.
Tab switches between content and buttons; `j/k` or left/right arrows select a
button, and Enter or a click activates it. Pane navigation remains available.

If a widget already handles navigation and clicks, use
`ActionButton::render(frame, area, focused, theme)` to draw one compact
button. It returns the exact rectangle to hit-test in either graphics mode.

Route it through `InputDispatcher`. `ActionPanelMessage::Content(message)` carries
child messages; `Action(action)` requests application work. Shortcuts appear in
active input/help and yield to child text/filter modes. This is widget composition,
not an additional pane or layout entity.

### Confirm an application decision

Use `myr::confirmation::UnsavedChanges<T>` to ask about an action that would
leave a changed draft. `T` is the app's action, such as opening a file by path
or quitting. It need not implement `Clone`.

1. Create the widget with `UnsavedChanges::new("Save your changes?")` or use
   `with_labels(message, save, discard, cancel)` for custom labels.
2. When the app detects changes, call `request(action)` and focus the prompt.
   Each request replaces the previous one and selects Save. Use `is_pending()`
   to control pane availability.
3. Handle the single `UnsavedDecision<T>` returned by the widget.

| Decision | App responsibility |
| --- | --- |
| `Save(action)` | Validate and save. Keep the action if the write needs a filename or runs in the background. Continue only after success. |
| `Discard(action)` | Carry out the action without saving. |
| `Cancel` | Keep the draft and return to editing. Escape and Parent also send this decision. |

If another route closes the prompt, call `cancel()` to drop the request
silently. This does not cancel a write the app has already started.

For other choices, `Confirmation::new(message, choices, cancel_id)` displays typed, labeled choices.
The cancellation ID must be present and is selected by default. Use
`.with_initial(&id)` to explicitly choose a different initial action. Enter/click
returns that choice; Escape or Parent returns the cancellation ID. Filtering,
sorting and multiselection are disabled.

Place it in an ordinary fixed or floating pane. The app handles the returned ID,
including validation, saving and pending navigation; the widget performs no I/O.

## Forms

`FormSession` composes fields, focus, and a scoped keymap. Call `open()` to
review a draft in Normal mode or `open_new()` to start typing in the first
field. Reopening with `open_new()` keeps the draft and returns focus to that
field. Both honor [external editor settings](#edit-forms-as-json). The host handles saves.

```mermaid
flowchart TB
    accTitle: Handling a form save
    accDescr: The host validates and persists the draft. On success it marks the form saved and can close the pane. Failure keeps the draft for correction.
    E[Edit fields] --> S[Save intent]
    S --> V{App validation / persistence}
    V -->|success| B[mark_saved: new baseline]
    V -->|failure| D[Keep draft and show error]
    B --> C{SaveClose?}
    C -->|yes| X[Host closes pane]
    C -->|no| E
```

| Control | Interaction |
| --- | --- |
| Normal mode | `j` and `k` move between controls. `i` starts editing. Enter edits or invokes a field's custom action. |
| Tab / Shift-Tab | Cycle forward or back in the current mode, including through buttons. In Insert mode this accepts a pending choice. |
| Text field | Enter or Escape keeps the draft and returns to Normal on this field. |
| Textarea | Enter inserts a newline. Escape finishes editing. Multiline paste keeps line breaks. |
| Open select | `j`, `k` or arrows preview a choice. Enter accepts it in place. Escape cancels it. Both return to Normal. |
| Submit button | Enter or a click requests submission. Tab never submits. Escape in Insert returns to Normal. |
| Optional Cancel button | Enter or a click reports `Action::Escape`. The host decides whether to discard the draft. |

The Normal-mode submit shortcut requests a save by default. Call
`Button::focus_on_shortcut()` on the submit button to make the shortcut
focus it instead. Chain `.with_cancel(PaneId("cancel"))` after `.with_submit(...)`
to put both buttons on one row. When only one fits, Tab moves between them.
Use `session.status_line(theme)` in a heading to show the
active field and pending choice. Pass `session.hints()` to the action catalog
for shortcuts that follow the focused field.

Give the form the available pane body. `form.height()` reports its preferred
height. In a short pane Myr compacts the button and scrolls to the active
field. To show guidance or a validation error below the controls, call
`session.render_with_feedback(frame, view, hint, error.as_deref())` from the
widget's render method. Guidance appears only when all fields fit. Errors
take priority over guidance and leave room for the focused control.

Current values belong **in fields**. Labels name the field. Empty placeholders
are display-only and never become stored values.

The built-in command input and suggestions appear at the bottom of the form pane.
They provide `:w` (Save) and `:wq` (SaveClose). The form
neither persists nor closes itself. After successful persistence, call `mark_saved`;
only then honor SaveClose. `with_host_commands()` lets an app provide its own
command UI. `InputDispatcher::active_for(...).actions(...)` includes the active
widget's `commands()` automatically, with pane scope. Form commands take precedence
over application save commands while the form is focused.

`FormSession` accepts `Event::Action` directly and maps its field bindings to the
containing pane. Custom wrappers forward `context`, `bindings`, `commands`, and
`event`; `WidgetRef` and `#[derive(Widget)]` already do this. Applications do not
need to translate actions into synthetic keys or list all form pane IDs.

Word deletion works in filters, commands, text fields, and textareas:
`Alt-Backspace`, `Ctrl-Backspace`, or `Ctrl-w`. On macOS, Option-Delete must be sent
as Alt/Meta by the terminal. It removes the previous whitespace-delimited word
and trailing whitespace while preserving text after the caret.

### Adjust values in place

Use `Field::on_adjust` for settings with a useful step size or preset list.
In Normal mode, `h/l`, Left/Right and the clickable chevrons change the draft.
Enter still edits or invokes [the field's custom action](#fields-that-open-an-application-selector).

```rust
use myr::{focus::PaneId, form::{Field, Form, Step}};

let id = PaneId("volume");
let volume = Field::new(id, "Volume (%)", "50")
    .on_adjust(|value, step| {
        let n = value.parse::<i32>().ok()?;
        Some(n.saturating_add(5 * step.delta()).clamp(0, 100).to_string())
    });
let mut form = Form::new(vec![volume]).unwrap();
form.adjust(id, Step::Next);
assert_eq!(form.value(id), Some("55"));
```

The callback receives the stored string and `Step::Previous` or `Step::Next`.
Return `None` to keep the current value. For a select, return a stored option
value. For a single line, press `i` or click the value to type an exact value.
Typing or pasting replaces the underlined text. Move the cursor first to
edit just part of it. Validate the final value in the host before applying it.

### Prepare a form submission

`FormSession::prepare_submission(mode)` returns a `Submission` snapshot without
validating domain rules, writing data or marking the draft saved. Read its
`values()` as field ID/string pairs; `is_empty()` identifies an empty changes patch.

| `SubmissionMode` | Fields included |
| --- | --- |
| `All` | Every field, including unchanged defaults |
| `Changes` | Only changed fields, including explicit empty strings |

| `SubmissionError` | Cause |
| --- | --- |
| `EditorActive` | An external editor is still active |
| `EditorDraftPending` | Retry or discard the pending draft from the external editor |
| `MixedField(id)` | `All` cannot supply a single value for this unresolved mixed field |

Unconfirmed select highlights are excluded; submissions use accepted values.
Preparation preserves text whitespace and leaves focus and dirty state unchanged.
Use it from every app save path, including save-before-quitting. After successfully
persisting the current draft, the app calls `form.mark_saved()`.
See [batch editing](../recipes/batch-editing.md#validate-and-save-a-patch).

### Edit forms as JSON

Register `FormSettings::layout_settings()` as the form pane's `PaneSpec::widget`
contract. Both embedded app defaults and user overrides can then declare:

```myr
pane brush {
  editor: { enabled: true, open: 'form', mode: 'auto' }
}
```

| `editor` key | Default | Effect |
| --- | --- | --- |
| `enabled` | `false` | Enable Normal-mode `e` and `:edit` on the form |
| `open` | `'form'` | Use `'editor'` to open the JSON editor immediately on entry |
| `mode` | `'auto'` | Use the current multiplexer or suspend. Other choices are `'suspend'`, `'zellij'` and `'rex'`. |

With editing enabled, `FormSession::open()` uses `editor.open` to choose
between the form and the JSON editor.

After preparing a draft, apply the resolved pane settings with
`pane.widget.configure(&mut form)`, then call `form.open()`. Reapplying settings
preserves the draft and does not launch an editor. For a button that opens a form,
`ActionButton::editable()` makes `e` / `:edit` invoke its existing action; the
destination form's entry setting determines whether the form or JSON appears.

The editor receives a private, pretty-printed JSON object: stable field IDs are
keys and field values are strings, including select values. On successful return,
Myr validates the complete object before changing the form. App validation and
persistence still happen through Apply, `:w`, or `:wq`.

> [!NOTE]
> Invalid JSON, unavailable select choices, a failed editor exit, or a concurrent
> form change leaves the form unchanged. The pane shows an error and keeps the
> editor draft. Retry with `e` / `:edit`, or use `:discardEdit` to discard that draft.

A `ConfiguredApplication` routes a completion to the widget that requested
it, even if focus changes. A custom host can pair
`InputDispatcher::take_editor_request` with `InputDispatcher::editor_finished`.
Use `InputDispatcher::editor_owner()` to identify the pane to retain while the
widget editor runs. `WidgetRef`, `#[derive(Widget)]` and `ActionPanel` forward
the hooks. A custom wrapper must forward them to its contained form.

See [External editors](../recipes/external-editors.md) for `$EDITOR`, multiplexer
selection, and the suspend fallback.

### Fields that open an application selector

```rust
use myr::{focus::PaneId, form::Field};

let owners = Field::textarea(PaneId("owners"), "Owners", "Alex", 2)
    .on_activate("chooseOwners", "Choose account owners");
```

In Normal mode, Enter, a content click, or `Event::Action(Action::Accept, 1)`
emits `Action::Custom("chooseOwners")`. Focus stays on the field and its value stays
unchanged. The label appears in the form's bindings for contextual help. Clicking
the border only focuses the field.

The host opens its selector and writes back accepted values. Cancel leaves the
original draft intact. `i` still enters direct editing; Insert-mode typing, Enter,
and paste retain the field's usual behavior. Options, validation and persistence
remain application-owned.

## Selection and files

`ChoiceDialog` provides a filterable list with Accept/Close results. `FilterSession`
snapshots query and position: Enter keeps the filter; Escape restores the snapshot.
With `multi_action`, Space toggles marks and Enter accepts all marks, including hidden
ones. Enter while filtering first accepts the filter. The host decides what an empty
selection means.

`FileBrowser::replace` takes a native directory and entries with unique `PathBuf`
identities. The host controls directory reads, allowed paths, symlinks and file
opening. Labels, search text and clipboard text are for display and can be lossy.

`FileBrowser::action` returns a `myr::file_browser::Outcome`.

| Variant | Meaning |
| --- | --- |
| `None` | No host action. Widget dispatch reports this as handled. |
| `Browse(String)` | Text submitted with `o` and Enter. The prompt starts empty if the current path is not UTF-8. |
| `Directory(PathBuf)` | Native directory entry or parent. At the root, Parent returns the current directory. |
| `Accept(Vec<PathBuf>)` | Marked files across listings and filters, or the focused file on Enter without marks. |
| `Close` | Close the browser. |

`:confirmFiles` returns only marked files, even if the list is empty.

**Migrating from a single `Browse` arm.** Add a `Directory(path)` arm to exhaustive
matches. Pass its path through unchanged, even for UTF-8 names. Keep expression
parsing and relative path resolution in the `Browse(text)` arm. `focus_at` only
focuses a row.

## Period picker

Enable `period-picker` for an expression input, preset select, and resolved preview.
The host supplies presets, applied bounds, and an explicit calendar context.

| Action | Result |
| --- | --- |
| Open picker | Select the first preset matching the applied bounds; otherwise Custom range |
| Edit expression / choose preset | Update preview only |
| Apply, Enter on Apply, or `:wq` | Emit Apply with `close: true` |
| `:w` | Emit Apply with `close: false` |
| Cancel after an earlier apply | Keep the applied range; discard later draft changes |

Relative expressions resolve to frozen inclusive bounds; unrestricted is `None`.
Invalid presets are ignored when matching. The picker performs no report query or
model discovery. The pure calendar logic also lives in [myr-period](../../../myr-period).

**Related:** [Utility panes](utility-panes.md) · [External editors](../recipes/external-editors.md)

## Batch form drafts

`Field::mixed()` represents different source values without inventing a selectable
"keep" value. `Form::changes()` yields only edited fields, including explicit empty
strings. `FormSession` supplies `:clear` and `:resetField` for the focused field.
See [batch editing](../recipes/batch-editing.md) for selection, persistence, and JSON
editor behavior.
