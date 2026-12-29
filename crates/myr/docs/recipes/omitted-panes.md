# Keep omitted panes reachable

[Documentation](../guide.md) / Recipes / Omitted panes

**Let a narrow layout hide a pane without hiding the user's work.** This recipe
assumes your app already resolves layouts and retains its widgets between frames.
The same APIs work with Rust definitions and `.myr` configuration.

## Offer a pane chooser

With [configuration sessions](themes.md#connect-themes-to-your-app) connected,
Myr supplies `:panes`, its **Screen → Pane navigation** help entry, and the
chooser's focus lifecycle. Include `session.actions(...)` in discovery and let
`session.action(...)` handle framework commands. No chooser overlay or result
handler is needed in your app.

The registered pane is named `panes`. It opens floating by default, with the same
title, border and floating settings as other panes:

```text
pane panes { title: 'switch pane', floating: {width: 64, height: 18} }
```

To keep it visible, place it in a grid: `screen workspace [documents panes]`.
The same retained chooser works in either placement. Escape cancels its filter
first, then returns to the pane that opened it. Selecting a choice focuses that
pane without adding screen history. Resizing or reloading updates the choices
while retaining the query, selected identity and viewport.

The chooser lists panes used by any grid variant and the screen's `floating` list:

| Label | Selecting it does… |
| --- | --- |
| In layout | Focus the existing pane |
| Omitted · opens floating | Open the retained pane in a temporary float |
| Floating | Open a pane declared optional by the screen |

`/` filters by title, pane ID, or placement. The chooser never constructs an app
widget or loads domain data. For a custom integration, `pane::pane_chooser` still
returns a `ChoiceDialog<PaneId>` and leaves result handling to you. Use
`screen.layout().availability(terminal_size)` for membership in the selected grid.
This reports grid membership even when the terminal is too small to render it.

## Declare an optional pane

Keep a pane out of every grid variant but available through the same chooser:

```text
screen workspace { floating: ['notes'] } [documents]
```

The Rust equivalent is:

```rust
use myr::layout::{GridSpec, LayoutSpec, ScreenSpec};

let screen = ScreenSpec::new(
    "workspace",
    LayoutSpec::new(GridSpec::rows(&[&["documents"]])),
).with_floating(&["notes"]);
```

Both names must be registered in the application's pane catalog. No special app
placement branch is needed; `PaneHost::open` uses the resolved screen membership.
[Membership and override rules →](../layout.md#optional-floating-panes)

## Present the same widget

Retain one `PaneHost<()>` alongside each screen's ordinary `Focus` when your
widgets live in application fields. `ConfigSession` calls `open` for chooser
results. Your own focus actions can use the same method:

```rust
use myr::{
    focus::{Focus, PaneId},
    layout::ResolvedScreen,
    pane::PaneHost,
    render::Size,
};

fn open_notes(
    access: &mut PaneHost<()>,
    screen: &ResolvedScreen,
    terminal_size: Size,
    screen_focus: &mut Focus,
) -> bool {
    access.open(PaneId("notes"), screen.layout(), terminal_size, screen_focus)
}
```

Then integrate it with the existing frame and input loops:

1. Call `access.arrange(layout, terminal_size, content_area, &mut screen_focus)`
   instead of `layout.arrange`. Clear stale widget hit areas before this call.
   Draw the returned fixed targets; handle a size error with a resize message.
2. If `access.floating()` returns an ID, clear its floating rectangle and draw
   **the same retained widget** there. The app chooses the rectangle; resolved
   `screen.pane(id).unwrap().floating.area(content_area)` uses its existing
   floating settings. Set that area's focus geometry through
   `access.focus_mut(&mut screen_focus).set_area(id, rectangle)`.
3. Route input and hit testing through `access.focus(&screen_focus)` or
   `focus_mut`. A temporary float has its own focus scope, so background panes
   cannot receive pane input.
4. Let the widget finish or cancel its input mode first. When the host dismisses
   the float, call `access.close(&mut screen_focus)` and keep the widget state.

On live reload, validate and prepare the whole candidate, then replace the root
focus targets with `screen.layout().panes()`. Retain the existing `PaneHost` and
widgets. Defer reload while an input/dialog is editing if necessary; an open
Normal-mode float does not itself require deferral.

Keep updating the screen's geometry while the float is open. Resize or reload can make
its pane eligible for the grid again, but the float stays open until dismissed;
its grid slot stays vacant so the widget is never rendered twice. Closing returns
to the screen's retained focus, or a visible fallback if that pane was omitted.
Becoming visible again does not steal focus.

If a reload removes the pane from every grid and the floating list,
an open float keeps its draft and receives updated settings until you
dismiss it. You can reopen it once the layout includes it again. Making
the pane passive or unavailable closes it immediately on arrangement.

> [!IMPORTANT]
> Opening or closing a temporary pane is a presentation change. Do not call the
> router, create another view/model, or save/discard a draft as a side effect.
> A smaller viewport may clamp scrolling to keep the selected row or caret visible.

Widget storage remains your choice. `PaneHost<()>` coordinates placement while
widgets stay in your screen's fields. Use the same host as
[`PaneHost<W>`](../concepts/widgets-and-panes.md#fixed-and-floating-are-placements)
when an event-loop slot borrows from its collection of retained widgets.
`open` chooses presentation; `resume` and `stash` transfer retained widgets.

## Try the layout demo

In the [layout playground](../playground.md#try-configuration-and-periods):

1. Narrow the terminal below 100 columns. The **notes** pane disappears.
2. Run `:panes`, choose **notes**, and press Enter. The retained note opens floating.
3. Press `i`, type some text, then Escape to return to Normal mode.
4. Resize wider. The note stays floating. Press Escape again to close it.
5. Narrow and reopen it through `:panes`: your draft is still there. `:history`
   still has the same visits.

To try an explicitly floating pane, run `:go Floating`, then `:panes` and choose
**notes**. It starts closed at every terminal width. With user config enabled,
change its presentation live using:

```text
screen Floating { floating: [] } [table notes]
```

An already-open note stays floating until you close it. Then it appears in the
grid with the same draft. Remove the override to return it to optional placement.

The example note is kept in memory for the visit; it is not saved to disk. Its
filterable table likewise retains selection, marks, query, and viewport when omitted.
