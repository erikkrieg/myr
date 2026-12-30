# Keep omitted panes reachable

[Documentation](../guide.md) / Recipes / Omitted panes

When the terminal narrows, move a pane out of the grid without losing
its draft. Users can reopen it with `:panes` or a shortcut. Try the
[layout demo](#try-the-layout-demo) to see it survive a resize.

<details>
<summary>Table of contents</summary>

- [Offer a pane chooser](#offer-a-pane-chooser)
- [Declare an optional pane](#declare-an-optional-pane)
- [Present the same widget](#present-the-same-widget)
- [Try the layout demo](#try-the-layout-demo)

</details>

## Offer a pane chooser

A [configured application](input-routing.md#use-the-configured-defaults)
supplies the chooser and handles focus. Include Commands in the grid or
the screen's `floating` list so `:` can open it. Keep each app widget in
the same `PaneWidgets` selector at every terminal size.

The registered pane is named `panes`. It opens floating by default, with the same
title, border and floating settings as other panes:

```text
pane panes { title: 'switch pane', floating: {width: 64, height: 18} }
```

To dock the chooser, put `panes` in the grid alongside `documents`.
The same retained chooser works in either placement. Escape cancels its filter
first, then returns to the pane that opened it. Selecting a choice focuses that
pane without adding screen history. Resizing or reloading updates the choices
while retaining the query, selected identity and viewport.

The chooser includes every grid variant and the screen's `floating` list.

| Label | What opens |
| --- | --- |
| In layout | Focus the existing pane |
| Omitted · opens floating | Open the retained pane in a temporary float |
| Floating | Open a pane declared optional by the screen |

`/` filters by title, pane ID or placement. The chooser doesn't load data
or create a second copy of the widget.

## Declare an optional pane

Keep a pane out of every grid variant but available through the same chooser:

```text
screen workspace { floating: ['notes', 'commands'] } [documents]
```

The Rust equivalent is:

```rust
use myr::layout::{GridSpec, LayoutSpec, ScreenSpec};

let screen = ScreenSpec::new(
    "workspace",
    LayoutSpec::new(GridSpec::rows(&[&["documents"]])),
).with_floating(&["notes", "commands"]);
```

Register all three panes in the catalog. A pane's own `floating` settings
control its size and position. [Screen membership](../layout.md#optional-floating-panes)
controls when it can open.

## Present the same widget

For a shortcut, call `self.focus_pane(NOTES)` in your configured app.
Myr focuses Notes in the grid when visible and opens the same widget as
a float otherwise. If you override `focus_pane`, prepare the destination
and call `self.try_focus_pane(id)`. It returns `Ok(false)` for an
unavailable target.

- **Resize** keeps an open float in place. Its grid slot stays empty until
  dismissal. Focus returns to the previous pane or a visible fallback.
- **Reload** can remove the pane from the screen. The float keeps its draft
  and receives settings until dismissed. It cannot reopen until the layout
  includes it again. Making the pane passive or unavailable closes it on
  the next arrangement.
- **Dismissal** changes focus without saving, discarding or navigating.
  For a temporary pane, `self.ui.dismiss_pane(&mut self.screens, NOTES)`
  follows its recorded opener. For a screen change, choose a
  [navigation policy](../concepts/navigation.md#coordinate-configured-screens).

<details>
<summary>Custom event loop with PaneHost</summary>

`AppSession` already owns a pane host. If you manage placement yourself,
keep a `PaneHost<()>` beside the screen's `Focus`. Use
`ConfigSession::actions` and `ConfigSession::action` for the built-in
chooser, or `pane::pane_chooser` for a standalone `ChoiceDialog<PaneId>`.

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

1. Call `access.prepare` with the resolved screen, terminal size, content
   area and screen focus on each draw. Keep updating the layout while the
   float is open. Use [the returned frame](../concepts/widgets-and-panes.md#share-the-rendering-loop)
   to draw fixed panes and the float once each.
2. Route input and hit testing through `access.focus(&screen_focus)` or
   `focus_mut`. The float's focus scope blocks input to panes behind it.
3. Let the widget finish or cancel its own input before calling
   `access.close(&mut screen_focus)`. Keep the widget for next time.

</details>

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
