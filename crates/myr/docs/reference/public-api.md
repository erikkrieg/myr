# Public API contracts

[Documentation](../guide.md) / Reference

The Myr 0.1 development line supports panes, input and Rust layouts with **no optional features**.
Enable `layout-config` to read `.myr` documents through `myr`.

## Cargo features

| Feature on `myr` | Public entry points |
| --- | --- |
| Default (empty) | `Widget`, `PaneHost`, `InputDispatcher`, forms, tables, `event`, `terminal::Program`, `terminal::Application`, `terminal::run`, `terminal::cell_size`, `terminal::window_size`, `graphics::Graphic`, `graphics::Image`, `graphics::Rgb`, `graphics::Mode`, `ScreenSession`, `RoutedSession`, `SettingsContract::new` |
| `layout-config` | `terminal::ConfiguredApplication`, `terminal::AppSession`, `terminal::Reloadable`, `terminal::run_configured`, `terminal::tick_configured`, `layout::PaneControls`, `layout::parse`, Serde decoders, `ConfigSession` (including `graphics` and `set_graphics`), `Application::configuration`, `ConfigRuntime`, scoped editing and catalog export |
| `derive` | `#[derive(myr::Widget)]` delegates to one field marked `#[widget]` |
| `json5` | `json5::highlight` and `json5::semantic` display even incomplete text |
| `kitty` | The runner presents images on compatible terminals. See [display preferences](../ui-styling.md#optional-kitty-graphics). |
| `kitty-zlib` | Enables `kitty` and uses adaptive, lossless compression for large uploads. |
| `native-clipboard` | `Clipboard::write` can send [text and encoded images](interaction.md#copy-original-content) to the local macOS pasteboard. |
| `draw-2d` | `graphics::Canvas` provides clipped pixel, line and rectangle drawing. |
| `draw-3d` | Enables `draw-2d` and adds `graphics::Camera` and depth-tested `graphics::Scene`. |
| `period-picker` | `period::PeriodPicker` uses host-supplied `Context` and `Range` |

The drawing features work independently of the terminal backend. Text-only
builds can use the same `Graphic` widgets and query `Mode` without pulling
in a Kitty encoder. Layout parsing needs no highlighting feature.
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
`ScreenNavigation::Visit` once the host has ruled out a no-op. Back restores the
previous visit's state. Both paths check protected forward entries and apply
the configured history limit. A configured host passes its existing pane
host and setup closure so layout and focus are validated before navigation.

## State and validation

- `FormSession::new` takes the submit button's ID and shortcut. Handle
  `form::SUBMIT` alongside `Action::Save` and `Action::SaveClose`. Validate
  and save the draft, then mark it saved only after success. Use
  `form::EDIT`, `form::DISCARD_EDIT`, `form::CLEAR_FIELD` and
  `form::RESET_FIELD` for the other built-in form actions.
- `TableSession::new` requires matching picker and cell IDs. Initial focus
  goes to the first row after sorting. Use `replace_items` or `replace` to
  refresh the data and retain state.
- [`PaneSpec::new(id, kind, minimum)`](../recipes/configuration.md#register-the-available-panes)
  uses the ID as the layout name. Call `with_settings` to expose widget options
  such as `TextSettings::default().layout_settings()` for text wrapping.
  `PaneCatalog::with_utilities(help, commands, panes)` includes both utilities.
- `SettingsContract::for_widget` registers the concrete widget's decoder.
  `ApplicationDefinition::resolve` decodes the merged options and rejects
  the entire candidate configuration on error.
- `ConfigArgs` selects the user layout path. Pass it to
  [`ConfigRuntime::watched`](../recipes/configuration.md#coordinate-the-config-lifecycle)
  to watch for edits and file creation. Passing `None` skips file access.
- [`ConfigArgs::export_catalog`](../../../../docs/catalogs.md#export-from-your-app)
  optionally handles `--export-catalog PATH` before startup. Return early on
  `true` or continue parsing the original arguments on `false`.
- [`AppSession::start`](../recipes/configuration.md#start-a-configured-screen)
  returns an `AppSession` and `ScreenSession` for the selected screen.
  `start_with_runtime` accepts a preloaded `ConfigRuntime`. Both take the
  same setup function as `reload_screen`. `terminal::run_configured` applies
  the initial settings, reports startup diagnostics and polls before each app
  tick. Manual hosts can call `Reloadable::apply_initial_config` once, then
  `terminal::tick_configured` per tick.
- [`AppSession::start_with_router`](../recipes/configuration.md#start-with-a-router)
  takes the router by value and returns an `AppSession` and a `RoutedSession`.
  Its setup function receives the route, resolved screen and whether a
  configuration path is set. Reuse it with `AppSession::navigate` and
  call `VisitWidgets::configure` with the destination selector
  before changing history.
- `ConfigRuntime::load` fails at startup if the embedded defaults are invalid.
  A bad override at startup reports an error and falls back to the defaults.
  Failed reloads leave the active configuration in place.

Keep models and pending work in the host. Borrow retained widgets for drawing
and dispatch. Validate widgets and stage focus and bindings before publishing
[configuration](../recipes/configuration.md). Disabling [table](tables.md)
filtering clears the query. Disabling multi-selection clears marks.

## Drawing and output

- [`myr::render`](../ui-styling.md#draw-in-terminal-cells) supplies frames,
  geometry, text, styles and the `Drawable` trait. `Surface` draws frames
  in memory. `Readout` displays labeled values in a panel or a heading.
- `Graphic` always draws its text widget first. The optional image closure
  runs only for a visible target on an enabled graphics frame. Clones of
  `Image` share immutable RGB8 bytes. Use `Image::size` for source dimensions.
- [`ConfiguredApplication::draw_screen`](../recipes/input-routing.md#use-the-configured-defaults)
  arranges panes between header lines and a one-row footer. On very short
  screens the header shrinks first, then the footer. A pane spanning the
  entire grid gets a terminal size hint including the requested header and
  footer. Other panes report their own minimum and available cells.
- [`AppSession::standard_hints`](interaction.md#shortcut-hints) selects
  shortcuts for common modes and built-in panes. `ActionCatalog::hint_line`
  and `hint_groups` resolve the active keys and fit whole hints into the row.
- `ConfiguredApplication::prepare_screen` returns a [`terminal::ScreenFrame`](../concepts/widgets-and-panes.md#share-the-rendering-loop)
  for custom drawing with the same resize guidance and an optional float anchor.
- For custom geometry, use `PaneControls::prepare` or `prepare_anchored` with
  [`ConfiguredApplication::draw_widgets`](../recipes/input-routing.md#use-the-configured-defaults).
  Myr draws utility panes and the widgets selected by `PaneWidgets::select`.
  The first plain ASCII letter or digit bound to `FocusPane` in Normal mode
  is highlighted when it occurs in the title with matching case.
- `PaneWidgets::decorate` customizes the pane before drawing. For a custom
  callback, `ConfiguredApplication::draw_panes` passes only content panes
  to the app. `PaneControls::draw_widget` draws one such pane.
- `PaneHost::prepare_anchored` positions the active float inside a visible
  fixed pane. A missing anchor uses the same content area as `prepare`.
- [`terminal::WakeHandle::current()`](../concepts/background-work.md#wake-the-ui-from-your-own-worker)
  gives app-owned workers a cloneable handle to this thread's terminal runner.
  Call `wake()` after publishing data to request a tick. Calls may coalesce.
  The app decides whether to redraw. When the terminal cannot wait on input
  and notifications together, Myr uses a short input timeout while a handle exists.
- `Application::next_tick` requests an earlier wake-up. The runner can still
  handle input first. `Application::background_output` opts into one in-flight
  frame on a graphics-capable terminal. It defaults to synchronous output.
- `Application::frame_presented` receives `terminal::FrameStats` after the
  runner flushes a frame. Its timestamps cover drawing through output flush.
  The terminal can still be compositing the image at that point.
- [Performance diagnostics](../recipes/performance.md) are opt-in. Return
  a `perf::Observer` from `perf_observer` on your runner trait to receive
  `perf::Sample` events, or set `MYR_PERF` for a report on exit. Neither
  mechanism adds a pane or schedules redraws.

## Input ownership

For a small keyboard app, implement `terminal::Program` and call `run()`.
Only `draw` is required. Report the current `mode` when accepting text.
See [application controls](interaction.md#application-controls) for overrides.

For [configured screens](../recipes/input-routing.md#use-the-configured-defaults),
implement `terminal::ConfiguredApplication`. Myr supplies `terminal::Application`
for that type. Use `AppSession::screen_controls` with a `ScreenSession`
or `AppSession::controls` for separate borrows. The `AppSession::visit`
alias only borrows controls.
[Reloadable](../recipes/configuration.md#reload-a-configured-application) coordinates validation,
input deferral and publication.

Implement `terminal::Application` directly for a host that needs raw events or
its own input protocol. `InputDispatcher::default()`
supplies Shift+H/J/K/L and returns `Action::QUIT` to that host. An app that
already handles `Action::Custom("quit")` can keep that handler.

Consider **j** in Normal mode on a focused `TableWidget` with default controls.

1. `terminal::dispatch` checks the optional `ConfigView`. Framework panes
   handle their input and forward unconsumed actions to `Application::action`.
   The [default event handler](interaction.md#terminal-input) delivers the
   table key to `Application::input` as a `WidgetEvent::Key`.
2. The host passes the key once to
   [`PaneControls::event`](../recipes/input-routing.md#route-a-configured-screen),
   `ConfigSession::input(...).event(...)` or `InputDispatcher::event`.
   `PaneHost::focus` gives an active float priority over the screen.
3. Widget bindings shadow overlapping host sequences. **j** resolves to
   `Action::Down`. `PaneHost::route_event` offers it to the table first.
   The table moves its cursor and returns `Outcome::Handled`.
   The host requests a redraw and stops routing.

Pane mode bypasses the widget unless an overlay is active. A declined action
can fall back to pane navigation. `PaneControls` returns `PaneResult` after
handling mouse focus and utility completion. With the lower-level dispatcher,
handle a returned `InputResult::Action`
with its count or a `Message` as typed intent. Never replay the key. For
`Focus`, forward the mouse press once if the host switches panes.
See [input routing](../recipes/input-routing.md).

Normal and Visual modes reserve **y** for copy. `Widget::copy_text` can supply
text, return `None` for the captured interior or return an empty string to skip
copying. The configured runner handles capture and delivery. Custom loops
capture the pane and drain `Clipboard::take_copy`.
Use `InputDispatcher::delegate_yank` to handle `Action::Yank` for specific
panes and supply original content through `Clipboard::write`.

## Compatibility

Patch releases preserve public behavior and accepted configuration. Breaking
Rust or [layout language](../layout.md) changes require an upgrade note and a
minor version bump before the next tagged release. Guides follow `main`.
When upgrading, review the [changelog](../../../../CHANGELOG.md) and the
public API diff for the default build and the features you enable.

| Surface | What counts as a compatibility change |
| --- | --- |
| Traits | Required methods and tighter bounds affect implementors of `Widget`, `terminal::Program`, `terminal::ConfiguredApplication`, `terminal::Reloadable`, `terminal::Application`, `screen::Route`, `screen::ScreenCatalog` and `text::TextLine`. |
| Enums and structs | New variants break exhaustive matches on `Action`, `Mode`, `widget::Event`, `Outcome`, `InputResult` or `layout::Value`. Required fields break struct literals. |
| Identifiers | Preserve documented command names, aliases, settings and emitted `Action::Custom` tokens such as `"submit"`. Labels and error prose can change. |
| Cargo and derive | Existing feature combinations, default exports, derive paths and helper attributes must keep compiling. |
| Terminal types | Use `myr::render` and `myr::event`. Direct [Ratatui interoperation](../ui-styling.md#use-a-ratatui-widget-directly) and `myr::crossterm` remain available. An incompatible backend update changes the identity of shared frame and event types in public signatures. |
| Stored formats | Catalogs and recovery data have independent versions. Re-export catalogs for matching tools. Preserve drafts on version errors. |
