# Route pointer input between two tables

[Documentation](../guide.md) / [Input routing](input-routing.md) / Pointer input

Give two panes different click policies while keeping keyboard focus, row
selection and copy consistent. **Inspect** previews a row on click and opens it
on Enter. **Quick** previews on hover and opens on click. Opening a job changes
the status line so you can see which event reached the app.

In a [Myr project](../getting-started.md) with `layout-config` enabled, put
[main.rs](../../examples/pointer-tables/main.rs) and
[tests.rs](../../examples/pointer-tables/tests.rs) together in
`examples/pointer-tables/`. Run `cargo run --example pointer-tables` in an
interactive terminal. Try 96 columns by 16 rows to make both tables scroll.
`cargo test --example pointer-tables` exercises the same panels in memory.

## Deliver the press once

1. In `App::draw`, call `PaneHost::prepare` each frame. This registers pane
   rectangles. Render each retained panel with `Pane::with_widget` so its
   table records the current row positions.
2. In `App::dispatch`, let `ConfigSession::input` select the focused panel by
   `PaneId`. A press over another pane returns `InputResult::Focus(id, mouse)`.
3. In `App::handle`, apply the host's focus policy. When `focus_visible(id)`
   succeeds, dispatch `WidgetEvent::Mouse(mouse)` once more. The new panel
   receives the press. Redraw even if it ignores a click on empty space.

The example leaves `Ignored` events alone. Wheel down over **Quick** while
**Inspect** has focus. Neither table moves. Wheel down over the **Inspect**
body and it scrolls three rows. Scroll back up. Focus stays in **Inspect**.
To scroll an unfocused pane,
[route the wheel explicitly](../reference/interaction.md#rows-and-scrolling).

## Separate preview from activation

The `panel` function enables `TableOptions::activate` for Enter in both panes.
It wraps each table with `with_selection_events()`. Only **Quick** enables
`with_click_activation(true)` and `with_hover_selection(true)`.
`Application::mouse_tracking` requests `MouseTracking::Motion` so the terminal
also sends movement without a button press.

- Click Job 02 in **Inspect**. The status reads **Preview job 02**. Press
  Enter to get **Opened job 02**.
- Click Job 03 in **Quick**. The same press moves focus and emits
  `Activated(3)`. Move over Job 04 to get `Changed(Some(4))` without opening it.

## Copy rows without the button

`ActionPanel` combines a table and a Refresh button. Dispatch input to the same
composite you draw. It forwards **both** [copy methods](../reference/interaction.md#copy-pane-text)
to its content. If your own wrapper holds a `SelectionTable` named `table`,
include these methods in its `Widget` implementation.

```rust,ignore
fn copy_text(&self) -> Option<String> {
    self.table.copy_text()
}

fn copy_regions(&self) -> Option<Vec<myr::ratatui::layout::Rect>> {
    self.table.copy_regions()
}
```

Preserve `Some(String::new())` for an empty copy and `Some(vec![])` for no
visible cells. Returning `None` would ask for pane fallback, which can include
the button. The rectangles already use terminal coordinates from the last draw.

Click Job 01 in **Inspect**, press Space to mark it, then mark Job 03.
Type `/03` and press Enter. Press `y`. The copied text, with escapes shown, is
`"Job 03\t3\nJob 01\t1"`. Only Job 03 flashes because the filter hides Job 01.
The configured runner handles the clipboard write if the terminal allows OSC 52.
Press Escape to clear the marks.

## Preview a theme and refresh the data

1. Press `t`, move down one theme and press Escape to cancel. Repeat and press
   Enter to accept. With color enabled, **Job (role)** follows the accent on
   every draw. **ms (literal)** keeps the accent captured by `theme.line` in
   `Jobs::snapshot`. The job formatter and sort-key counters both stay at 24.
   The theme choice lasts for this session.
2. Press `r` to swap in a second sample. Both counters rise to 48. Job 03 now
   takes 22 ms. Each panel receives the new cells and search items through
   `replace_items`, keeping its own query, sort choice and surviving cursor ID.
   The literal column now uses the accepted accent.
3. Press `q` in Normal mode to exit.

In your app, [refresh the cached cells](../reference/tables.md#refresh-cached-cells)
on a data change. Keep the current screen and its table sessions in place.
Neither a theme preview nor a refresh needs a new history entry.
