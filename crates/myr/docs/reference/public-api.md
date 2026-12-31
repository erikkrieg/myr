# Public API contracts

[Documentation](../guide.md) / Reference

Myr's default build includes widgets, Rust layouts, keyboard and mouse
input, navigation, background work and performance diagnostics. Enable
`layout-config` to load `.myr` files and run a configured application.

<details>
<summary>Table of contents</summary>

- [Cargo features](#cargo-features)
- [Navigation and history](#navigation-and-history)
- [State and validation](#state-and-validation)
- [Drawing and output](#drawing-and-output)
- [Input ownership](#input-ownership)
- [Compatibility](#compatibility)

</details>

## Cargo features

| Feature on `myr` | Public entry points |
| --- | --- |
| Default (empty) | `terminal::Program`, `terminal::Application`, `terminal::run`, `Widget`, `pane::PaneHost`, `layout::ScreenSession` and `layout::RoutedSession` |
| `layout-config` | `App`, `widget::PaneWidget`, `terminal::ConfiguredApplication`, `terminal::AppSession`, `layout::PaneControls`, parsing, typed settings, reload, scoped editing and catalog export |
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
the configured history limit. Register screen setup once with
`AppSession::start_with_router`. Pass the navigation choice, catalog and
widget binding closure to `AppSession::navigate`. Manually configured hosts
can still supply a setup closure to `RoutedSession::navigate`.

## State and validation

- [`App::widget`](../recipes/configuration.md#choose-how-much-to-configure) uses
  `PaneWidget` to register presentation and input together. `ApplicationDefinition::home`
  supplies the same default row with Help and Commands for an explicit host.
- `ModelForm::new` binds `TextField` accessors to a draft. `apply` validates a
  cloned candidate before updating the saved model and the draft baseline.
- [`FormSession::new`](interaction.md#forms) takes the submit button's ID and
  shortcut. Use `open_new()` to start a new draft in Insert mode. Handle
  `form::SUBMIT` alongside `Action::Save` and `Action::SaveClose`. Validate
  and save the draft, then mark it saved only after success. Use
  `form::EDIT`, `form::DISCARD_EDIT`, `form::CLEAR_FIELD` and
  `form::RESET_FIELD` for the other built-in form actions.
- [`TableModel::new`](tables.md#share-a-model-between-views) pairs each
  record with a searchable item. Call `widget()` for each view and
  `replace_model` on each widget to publish an update. For a custom
  projection, `TableSession::new` needs matching picker and cell IDs.
  Initial focus goes to the first row after sorting.
- [`request::LatestWorker`](../concepts/background-work.md#load-only-the-latest-selection)
  keeps only the newest pending request. Reserve it for replaceable reads.
  Track [writes](../concepts/background-work.md#save-without-losing-the-originating-draft)
  until completion, even after the user leaves a screen.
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
- [`ConfigArgs::tools`](../../../../docs/catalogs.md#export-from-your-app) handles
  `--check-config PATH` and `--export-catalog PATH` before startup. Use
  `screen_tools` with the same setup as `AppSession::start` for a standalone screen.
- [`ConfigFiles`](../layout.md#shared-preferences) pairs an app override path
  with optional read-only preferences. `ConfigFiles::isolated(path)` disables discovery.
- [`AppSession::start`](../recipes/configuration.md#start-a-configured-screen)
  returns the UI and screen sessions. Use `start_with_router` for history
  or `start_with_runtime` for a preloaded `ConfigRuntime`. Myr reuses the
  setup function on reload.
- Invalid embedded defaults stop startup. A bad user file reports an error
  and falls back to the defaults. Failed reloads preserve the last good
  configuration. `terminal::run` binds widgets before entering the terminal
  and polls for changes before each app tick. Custom loops call
  `Application::initialize` once and `Application::tick` per tick.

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

Choose [one entry point](../guide.md) for the event loop.

| Host | Who handles input |
| --- | --- |
| [`Program`](interaction.md#application-controls) | Myr handles quit. Report the current mode while accepting text. Only `draw` is required. |
| [`ConfiguredApplication`](../recipes/input-routing.md#use-the-configured-defaults) | Myr dispatches through the active pane, then calls your message or action handler. Use `screen_controls` for shared widgets or `visit_controls` for state owned by a visit. |
| [`Application`](../recipes/input-routing.md#dispatch-to-the-retained-widget) | Your host controls raw events. `InputDispatcher::default()` provides Shift+H/J/K/L and returns `Action::QUIT` for quit keys. |

On a focused table in Normal mode, the widget binding for **j** takes
precedence over a host shortcut. The table handles `Action::Down` and
moves the cursor. Dispatch the key once. For an unhandled action, pass
the action and count to the app. In Pane mode, navigation bypasses the
widget unless an overlay is active.

`PaneControls` handles mouse focus and utility completion. With the lower-level
dispatcher, forward a press once after a successful `InputResult::Focus`
transition. See [input routing](../recipes/input-routing.md).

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
| Traits | Required methods and tighter bounds affect implementors of `Widget`, `terminal::Program`, `terminal::ConfiguredApplication`, `terminal::Application`, `screen::Route`, `screen::ScreenCatalog` and `text::TextLine`. |
| Enums and structs | New variants break exhaustive matches on `Action`, `Mode`, `widget::Event`, `Outcome`, `InputResult` or `layout::Value`. Required fields break struct literals. |
| Identifiers | Preserve documented command names, aliases, settings and emitted `Action::Custom` tokens such as `"submit"`. Labels and error prose can change. |
| Cargo and derive | Existing feature combinations, default exports, derive paths and helper attributes must keep compiling. |
| Terminal types | Use `myr::render` and `myr::event`. Direct [Ratatui interoperation](../ui-styling.md#use-a-ratatui-widget-directly) and `myr::crossterm` remain available. An incompatible backend update changes the identity of shared frame and event types in public signatures. |
| Stored formats | Catalogs and recovery data have independent versions. Re-export catalogs for matching tools. Preserve drafts on version errors. |
