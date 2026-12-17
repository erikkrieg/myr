# Public API contracts

[Documentation](../guide.md) / Reference

The Myr 0.1 development line supports panes, input and Rust layouts with **no optional features**.
Enable `layout-config` to read `.myr` documents through `myr`.

## Cargo features

| Feature on `myr` | Public entry points |
| --- | --- |
| Default (empty) | `Widget`, `PaneHost`, `InputDispatcher`, forms, tables, `terminal::Program`, `terminal::run`, `graphics::Graphic`, `graphics::Image`, `ScreenSession`, `SettingsContract::new` |
| `layout-config` | `layout::parse`, Serde decoders, `ConfigSession`, `Application::configuration`, `ConfigRuntime`, scoped editing and catalog export |
| `derive` | `#[derive(myr::Widget)]` delegates to one field marked `#[widget]` |
| `json5` | `json5::highlight` and `json5::semantic` display even incomplete text |
| `kitty` | The runner displays RGB images on compatible terminals. `graphics::Mode` reports availability. With `layout-config`, `ConfigSession::graphics` reports the [active display mode](../ui-styling.md#optional-kitty-graphics). |
| `period-picker` | `period::PeriodPicker` uses host-supplied `Context` and `Range` |

The five flags are independent. Layout parsing needs no highlighting feature.
The derive defaults to `::myr`. With explicit crate paths, a dependency named
`ui` uses `#[derive(ui::Widget)]` and `#[widget(crate = ::ui)]` on the struct.
Keep `#[widget]` on the delegate field.

`myr-layout` resolves the model without a terminal. `myr-language` enables
`myr-layout/serde` and provides parsing, formatting, edits and `myr-config`.
The `myr-lsp` executable and Neovim plugin install separately. `myr-neovim`
embeds syntax assets for the configuration editor.

## Navigation and history

`Router::goto` and `ScreenNavigation::Goto` leave the current route in place
when its parameters match. For a meaningful return to the same destination,
such as revisiting a heading after scrolling, call `Router::visit` or
`ScreenSession::visit` once the host has ruled out a no-op. Back restores the
previous visit's state. Both paths check protected forward entries and apply
the configured history limit. A configured host passes its existing pane
host and setup closure so layout and focus are validated before navigation.

## State and validation

- `FormSession::new` takes the submit button's ID and shortcut. The host
  validates and saves the draft, then marks it saved only after success.
- `TableSession::new` requires matching picker and cell IDs. Initial focus
  goes to the first row after sorting. Use `replace_items` or `replace` to
  refresh the data and retain state.
- `SettingsContract::for_widget` registers the concrete widget's decoder.
  `ApplicationDefinition::resolve` decodes the merged options and rejects
  the entire candidate configuration on error.
- `ConfigRuntime::load` fails at startup if the embedded defaults are invalid.
  A bad override at startup reports an error and falls back to the defaults.
  Failed reloads leave the active configuration in place.

Keep models and pending work in the host. Borrow retained widgets for drawing
and dispatch. Validate widgets and stage focus and bindings before publishing
[configuration](../recipes/configuration.md). Disabling [table](tables.md)
filtering clears the query. Disabling multi-selection clears marks.

## Input ownership

For a small keyboard app, implement `terminal::Program` and call `run()`.
Only `draw` is required. Report the current `mode` when accepting text.
See [application controls](interaction.md#application-controls) for overrides.

Use `terminal::Application` for a host that needs raw events, configured panes,
background work or its own shutdown protocol. `InputDispatcher::default()`
supplies Shift+H/J/K/L and returns `Action::QUIT` to that host. An app that
already handles `Action::Custom("quit")` can keep that handler.

Consider **j** in Normal mode on a focused `TableWidget` with default controls.

1. `terminal::dispatch` checks the optional `ConfigView`. Framework panes
   handle their input and forward unconsumed actions to `Application::action`.
   The table key reaches `Application::event`.
2. The host passes the key once to `ConfigSession::input(...).event(...)`
   or directly to `InputDispatcher::event`. Select the retained widget using
   `PaneHost::focus`, which gives an active float priority over the screen.
3. Widget bindings shadow overlapping host sequences. **j** resolves to
   `Action::Down`. `PaneHost::route_event` offers it to the table first.
   The table moves its cursor and returns `Outcome::Handled`.
   The host requests a redraw and stops routing.

Pane mode bypasses the widget unless an overlay is active. A declined action
can fall back to pane navigation. Handle a returned `InputResult::Action`
with its count or a `Message` as typed intent. Never replay the key. For
`Focus`, forward the mouse press once if the host switches panes.
See [input routing](../recipes/input-routing.md).

Normal and Visual modes reserve **y** for copy. `Widget::copy_text` can supply
text, return `None` for the captured interior or return an empty string to skip
copying. The configured runner handles capture and delivery. Custom loops
capture the pane and drain `Clipboard::take_copy`.

## Compatibility

Patch releases preserve public behavior and accepted configuration. Breaking
Rust or [layout language](../layout.md) changes require an upgrade note and a
minor version bump before the next tagged release. Guides follow `main`.
When upgrading, review the [changelog](../../../../CHANGELOG.md) and the
public API diff for the default build and the features you enable.

| Surface | What counts as a compatibility change |
| --- | --- |
| Traits | Required methods and tighter bounds affect implementors of `Widget`, `terminal::Program`, `terminal::Application`, `screen::Route`, `screen::ScreenCatalog` and `text::TextLine`. |
| Enums and structs | New variants break exhaustive matches on `Action`, `Mode`, `widget::Event`, `Outcome`, `InputResult` or `layout::Value`. Required fields break struct literals. |
| Identifiers | Preserve documented command names, aliases, settings and emitted `Action::Custom` tokens such as `"submit"`. Labels and error prose can change. |
| Cargo and derive | Existing feature combinations, default exports, derive paths and helper attributes must keep compiling. |
| Terminal types | Use `myr::ratatui` and `myr::crossterm`. An incompatible update changes the identity of frame and event types in public signatures. |
| Stored formats | Catalogs and recovery data have independent versions. Re-export catalogs for matching tools. Preserve drafts on version errors. |
