# Myr changelog

## Unreleased

The [release policy](docs/releases.md) explains how to pin a revision
and roll back. The changes below apply to the development line.

<details>
<summary>Table of contents</summary>

- [Performance](#performance)
- [Terminal input](#terminal-input)
- [Configured applications](#configured-applications)
- [Drawing in terminal cells](#drawing-in-terminal-cells)
- [Migration notes](#migration-notes)
- [Interaction changes](#interaction-changes)
- [Fixes](#fixes)
- [Developer tools](#developer-tools)

</details>

### Performance

- [`TableModel`](crates/myr/docs/reference/tables.md#share-a-model-between-views)
  pairs each record with one searchable item. Its views share cells and
  indexes. Save or release local table state between visits and restore it
  by ID, including the filter draft and its Escape destination.

- [`terminal::WakeHandle`](crates/myr/docs/concepts/background-work.md#wake-the-ui-from-your-own-worker)
  lets app-owned threads wake the UI after publishing a result or progress update.
  The app still decides when to redraw. The background Kitty writer also
  wakes the runner when a frame finishes.

- [`LatestWorker`](crates/myr/docs/concepts/background-work.md#load-only-the-latest-selection)
  runs replaceable reads in the background and wakes the terminal loop for results.

- [Measure input, ticks and frame output](crates/myr/docs/recipes/performance.md)
  with `MYR_PERF=1`, `MYR_PERF=json` or an app-owned `perf::Observer`.
  The [release benchmarks](docs/measurements.md) run separately from unit tests.

### Terminal input

- [History panes](crates/myr/docs/reference/utility-panes.md#history) can
  `reset` to the current entry after navigation without losing their settings.
- [Form actions](crates/myr/docs/reference/public-api.md#state-and-validation)
  have public constants such as `form::SUBMIT`. Existing action values and
  command names stay the same.
- [Widget editors](crates/myr/docs/recipes/external-editors.md) keep their
  original visit during an edit. `ScreenSession` now rejects navigation to
  another visit while a widget edit is pending. Apps that allow concurrent
  navigation can own editor requests and track the originating visit themselves.

- Request [terminal focus changes](crates/myr/docs/reference/interaction.md#terminal-input)
  independently of mouse tracking with `ConfiguredApplication::report_terminal_focus`
  or `Application::focus_reporting`. Existing defaults are unchanged.
- [Text views](crates/myr/docs/reference/interaction.md#search-a-text-view)
  now search with `/` and `?` and jump with `n` and `N`. In searchable text
  panes, `F1` requests Help.
- Use [delegated yank](crates/myr/docs/reference/interaction.md#copy-original-content)
  to copy original content from selected panes. The optional `native-clipboard`
  feature supports writing text and encoded images on macOS.

- Pane-specific shortcuts for lowercase `h` and `l` now work alongside
  [Shift+H/J/K/L pane navigation](crates/myr/docs/reference/interaction.md#choose-navigation-keys).
  The legacy table shortcut for opening rows no longer hides an explicit `l` binding.
- Use [`myr::event`](crates/myr/docs/reference/interaction.md#terminal-input)
  for keyboard and mouse types. `Application::input` receives widget input
  with key releases filtered out. Resize and terminal focus have separate
  callbacks. Existing `Application::event` overrides still receive raw events.
- [`terminal::cell_size()`](crates/myr/docs/reference/interaction.md#terminal-input)
  reports fractional pixel dimensions and the height-to-width ratio of one
  cell. It returns `None` when the terminal omits a measurement.
  `terminal::window_size()` still exposes the raw window dimensions.

### Configured applications

- [`persistence::StagedFile`](crates/myr/docs/concepts/background-work.md#save-without-losing-the-originating-draft)
  checks the destination against an app-defined revision before publishing a
  file. Configuration saves use the same check.

- [Start with a model and a save handler](crates/myr/docs/getting-started.md).
  `App` registers `PaneWidget` defaults, generates a home screen and shows
  contextual hints. The [directory](crates/myr/docs/tutorials/directory.md)
  adds a second pane and a draft per record.
- Configured apps inherit six [interface styles](crates/myr/docs/ui-styling.md#interface-styles).
  Preview them with `:style` and choose a background with `:background`.
  Classic remains the default.
- Set [shared preferences](crates/myr/docs/layout.md#shared-preferences)
  for theme, style, background and navigation. App overrides still win. Tools opt in with
  `--preferences PATH` and a catalog.
- Use the [live inspector](crates/myr/docs/reference/interaction.md#inspect-a-running-screen)
  to check layout, focus and shortcut routing with `MYR_INSPECT=1`.

- Myr routes configuration, widget and app editor results to the original
  owner. Replace overrides of `editor_request` and `on_editor_finished`
  with `app_editor_request` and `on_app_editor_finished` for app-owned
  edits. Use `on_config_editor_finished` to report settings results.

- Register managed screen setup once at startup. Remove the setup argument
  from `AppSession::navigate`. In `AppSession::switch_screen`, replace it
  with `None` or `Some(preferred_pane)`. For a one-off standalone setup
  use `switch_screen_with`. The low-level `RoutedSession::navigate` still
  accepts an explicit setup.

- `Focus::set_temporary_panes` and `AppSession::dismiss_pane` restore nested
  interactions by pane ID. `AppSession::set_pane_navigation` lets a configured
  pane dismiss or resume across visits after navigation succeeds.

- After a resize, Myr waits for the next drawing pass before accepting
  mouse input. A deferred pane copy expires when you leave a visit, even
  when the next visit uses the same screen and pane names.

- [Check screen layouts](crates/myr/docs/concepts/widgets-and-panes.md)
  with `PaneCatalog::check_screens`, `require_focus` and `allow_only`.
  Keys, hints and commands skip absent and passive pane destinations.
  Handle the new `Availability::RequiresPane(id)` variant in exhaustive
  matches to gate a custom action on the same rule.

- [Select widgets](crates/myr/docs/recipes/input-routing.md#route-a-configured-screen)
  with `WidgetRef::retained(&mut widget, map)` for a stable instance or
  `WidgetRef::view(widget, map)` for a fresh view or a per-item form.
  These replace `WidgetRef::new` and the `configure_on_select` and
  `configure_on_draw` flags. Pass `std::convert::identity` for the old
  `direct` case and `myr::widget::no_message` for `without_messages`.
  Widget type errors identify the screen, pane and expected Rust type.

- Replace `PaneWidgets::filter_actions` with
  [`action_availability`](crates/myr/docs/recipes/input-routing.md#disable-an-action).
  Return `Hidden` to keep an unlisted shortcut working or `Unavailable` to
  block the action. Use `action_label` for context-specific descriptions.
  Help and Commands refresh from their original pane while open.
- Move conditional `Focus::set_available` calls from `controls` to
  [`ConfiguredApplication::state`](crates/myr/docs/recipes/input-routing.md#use-the-configured-defaults).
  Resizing a screen, polling idle configuration and moving focus now work
  without borrowing the app's widgets. Use `try_focus_pane` when overriding
  the default focus behavior.
- [`terminal::run`](crates/myr/docs/recipes/configuration.md#reload-a-configured-application)
  now binds widgets and polls configuration for every `ConfiguredApplication`.
  Replace `run_configured` and the `Reloadable` implementation with `run`
  and `ConfiguredApplication::state`. Startup retains the setup function.
  Move extra checks to `prepare_config` and return an infallible update.
  Use `on_config_error` and `on_config_applied` for notifications.
  In custom loops, call `Application::initialize` and `Application::tick`.
- Use `settings.configure(&mut widget)` in place of `widget.configure_resolved`.
  Adapters forward validation and infallible application separately.
- [Routed apps](crates/myr/docs/recipes/configuration.md#start-with-a-router)
  move the router into `AppSession::start_with_router` and keep the returned
  `RoutedSession`. Remove the router argument from `AppSession::navigate` and
  use `ScreenNavigation::Visit` for a fresh copy of the same route. Bind with
  `|route, state, settings|` and read the active layout with `screens.screen()`.
  Startup, standalone switches and screen
  reloads now configure the screen's grids and floats by default. To keep
  shared widgets configured when omitted, replace `settings_scope` with
  `PaneWidgets::configure_when_omitted` and return true for those IDs.
  Use `ResolvedScreen::screen_settings` for
  screen members or `registered_settings` for the whole catalog.

- [`AppSession::switch_screen`](crates/myr/docs/recipes/configuration.md#start-a-configured-screen)
  switches layouts without creating a history entry. A failed setup leaves
  the active screen in place. Routers can now omit `ScreenCatalog::complete`
  if they have no suggestions.
- [`ScreenSetup::standard_with`](crates/myr/docs/recipes/input-routing.md#route-a-configured-screen)
  keeps the standard bindings while adding counted motions or extra groups.
  Use `Outcome::map` to translate just the messages from a child widget.
- [`TableWidget::from_items`](crates/myr/docs/reference/tables.md#retain-table-interaction)
  builds a searchable table. Access its selection with `rows()` and
  `rows_mut()`. Use `replace_search_items` to keep the cells or `refresh`
  to follow both ends of a selection as live readings change. Escape restores
  the previous search in the latest sort order.
- [Application errors](crates/myr/docs/recipes/input-routing.md#show-an-application-error)
  now use session storage by default. `AppSession::error_line` formats the
  message for a header or footer. Existing `set_error` overrides still work.
- [`AppSession::start_with_router`](crates/myr/docs/recipes/configuration.md#start-with-a-router)
  starts the UI on the current visit and preserves navigation history.
  Help and Commands return to the initially focused pane.
- [`ConfigArgs::tools`](docs/catalogs.md#export-from-your-app) handles
  `--check-config PATH` and `--export-catalog PATH`. `SettingsContract::with_integer`
  shares defaults, bounds and descriptions with both language tools.
- Use [`AppSession::standard_hints`](crates/myr/docs/reference/interaction.md#shortcut-hints)
  for screen navigation, Help, Commands, pickers and prompts. Combine
  `actions::hints::TEXT_SEARCH` with app actions using `ActionCatalog::hint_groups`.
- [`AppSession::start`](crates/myr/docs/recipes/configuration.md#start-a-configured-screen)
  sets up a watched configuration, the initial screen, focus, Help and Commands.
  Use `start_with_runtime` for custom loading.
- [`PaneSpec::new`](crates/myr/docs/recipes/configuration.md#register-the-available-panes)
  uses the pane ID as its layout name. Use `with_settings` to supply a widget
  contract, including `TextSettings::layout_settings` for wrapping.
  `PaneCatalog::with_utilities` registers Help and Commands alongside your panes.
- [`draw_screen`](crates/myr/docs/concepts/widgets-and-panes.md#share-the-rendering-loop)
  arranges configured panes between header lines and a footer, refreshes
  actions and shows resize guidance. Use `prepare_screen` for custom drawing
  or a dialog anchored to one pane.
- [`ConfiguredApplication`](crates/myr/docs/recipes/input-routing.md#use-the-configured-defaults)
  connects the terminal runner to `PaneControls`. Use `draw_widgets` to draw
  the widgets you already select for input. Add controls and footers with
  `PaneWidgets::decorate` or keep a custom callback with `draw_panes`.
- `ConfigArgs` handles `--config PATH` and `--no-config` in your argument
  loop. `ConfigRuntime::watched` honors `NO_COLOR` and can watch for the
  first creation of an override file.
- [`ActionCatalog::hint_line`](crates/myr/docs/reference/interaction.md#describe-actions-once)
  fits whole hints to the available width using the active bindings.
  Page Up and Page Down display as `PgUp` and `PgDn`.

### Drawing in terminal cells

- Use [`myr::render`](crates/myr/docs/ui-styling.md#draw-in-terminal-cells)
  for frames, geometry, styles, text and custom drawing. `Readout` shows
  labeled values in a panel or a single row. `Surface` provides an
  in-memory frame for previews. Existing Ratatui widgets still work.

### Migration notes

- **Screen spacing.** Myr leaves one row between the panes and the footer
  when the layout fits. Desktop can also add a row below the header. Use
  `ScreenFrame::body` for custom drawing and check compact layouts at their
  minimum height.
- **Settings and tools.** When matching configuration sources or catalog
  kinds exhaustively, handle `Layer::Preferences` and
  `catalog::Kind::Integer { min, max }`. Standard `ui.myr` paths now pick up
  [shared preferences](crates/myr/docs/layout.md#shared-preferences). Use
  `ConfigRuntime::load_files` with `ConfigFiles::isolated(path)` for an app-only file.
- **Directory example.** Pass its override with `--config PATH`. The
  example now uses the same flags as the profile editor.
- **Catalog exports.** `TableOptions::filter_sort_settings()` now describes
  `filtering` and `sorting`. `TextSettings::layout_settings()` describes
  `wrap`. Form and choice settings also include their editor and filter
  descriptors. Remove manual exports of these keys to avoid duplicate paths.
  Register [custom settings](docs/catalogs.md#describe-application-settings)
  on the corresponding contract with `with_catalog_settings`.
- **Command metadata.** If you construct `Command`, `CommandName` or `Binding`
  with a struct literal, add `requires_exact_name: false` to keep fuzzy
  activation. The existing constructors supply this default.
- **Graphics.** `app.graphics` is now a framework setting. Move any custom
  setting with that name under an app-specific key. When constructing
  `myr::layout::AppSettings` or `myr_layout::AppSettings` directly, initialize
  `graphics` with
  `Setting::default(GraphicsPreference::Text)`. Apps with the optional
  [Kitty backend](crates/myr/docs/ui-styling.md#optional-kitty-graphics) can
  request `'kitty'` with automatic text fallback or start in `'text'`.
  `:graphics` switches the current session without a default key binding.
  `graphics::Graphic` pairs a text widget with a lazy `Image` in every build.
  Optional `draw-2d` and `draw-3d` features supply a canvas and a depth-tested
  scene. `kitty-zlib` can compress large uploads. Animated apps can schedule
  their next frame with `Application::next_tick`, opt into background output
  and collect `FrameStats` on presentation. `ConfigSession::set_graphics` lets
  an app change the display for one session in a text or graphics build.
- **Pane navigation.** The default profile for `.myr` layouts and
  `InputDispatcher` is now `shiftHjkl`. This also affects existing apps that
  omitted the setting. To retain the previous controls, set
  `app { navigationKeys: 'hl' }` or call
  `input.configure_navigation(NavigationKeys::Hl, back_to_parent, &mut focus)`.
  Explicit profiles and user overrides still apply.
- **Layouts.** Replace nested groups and track sizing with flat, equal cells.
  Repeat pane names for rectangular spans and use terminal-size conditions
  for alternate grids. In Rust, use `GridSpec::rows` and `LayoutSpec::variants`.
  Declare optional panes with `floating`. See the [layout guide](crates/myr/docs/layout.md).
- **Settings and colors.** Rename any pane or screen named `app`. That name
  is reserved for application settings. Use `ApplicationDefinition::new`
  and handle `EditScope::Application`. Replace the `chart` color with `accent2`
  and `Role::Chart` with `Role::Accent2`.
  [Four accents](crates/myr/docs/reference/palettes.md#four-accents)
  are available. After saving a [file-backed theme](crates/myr/docs/recipes/themes.md),
  take the candidate from `ConfigSession::take_update`, validate the full
  configuration and call `publish` at a safe boundary.
- **Pane shortcuts.** Move any pane shortcut bound to lowercase `y` to an
  unused key, for example `Y` if available. The pane macro rejects it at
  compile time and runtime declarations return an error. The key belongs
  to yank in Normal and Visual modes.
- **Partial tables.** If the app supplies filtered rows, include fresh
  cells for changed rows in the filter's cancellation snapshot as well as
  changed marks. Rebuild the host projection after Escape. See the
  [two-row example](crates/myr/docs/reference/tables.md).
- **Native paths.** Handle `file_browser::Outcome::Directory(PathBuf)`
  separately from typed `Browse(String)` requests. Keep the native path
  intact. See [file selection](crates/myr/docs/reference/interaction.md#selection-and-files).
- **Tools and recovery.** Re-export [catalogs in format 7](docs/catalogs.md#catalog-compatibility)
  and update the CLI, server and plugin together. Opt-in [draft recovery](docs/config-recovery.md)
  uses version 2. Preserve older drafts and transfer edits to a new buffer.

### Interaction changes

- [`UnsavedChanges<T>`](crates/myr/docs/reference/interaction.md#confirm-an-application-decision)
  holds an action until the user chooses Save, Discard or Cancel. The app
  still owns its draft and writes.
- [`Command::require_exact_name`](crates/myr/docs/recipes/input-routing.md#keep-risky-commands-searchable)
  keeps commands searchable and prevents activation from a partial match.
  The opt-in `Command::force_quit()` (`:forceQuit` or `:q!`), `:discardEdit`
  and `:discardConfig` use this check.
- [Tables](crates/myr/docs/reference/tables.md#retain-table-interaction) can
  place filter and sort controls on the bottom border with
  `TableWidget::with_controls_on_bottom_border()`. The default stays above
  the column names.
- `Pane::controls_area` returns the row for [pane controls](crates/myr/docs/concepts/widgets-and-panes.md)
  so apps can fit labels and position click targets.
- **[Application controls](crates/myr/docs/reference/interaction.md#application-controls).**
  A display can implement `terminal::Program` with only `draw`. Myr handles
  `q` and Ctrl-C. Override `quit_requested` to protect drafts. Multi-pane
  apps can handle `Action::QUIT` from `InputDispatcher::default()`.
  `Keymap::application` accepts overrides and `Keymap::new` stays explicit.
- **[Navigation](crates/myr/docs/concepts/navigation.md).** Shift+H/J/K/L
  moves between panes by default. Enter activates. Escape cancels the local
  interaction first, then requests the parent where enabled. Back restores
  a visit. Use `visit` to revisit a matching route with new state.
  Choose `hl` or `escapeEnter` with
  [navigationKeys](crates/myr/docs/reference/interaction.md#choose-navigation-keys).
- **Commands.** Use `Command::go` in a route-aware dialog for both `:go`
  and `:goto`. Keep `:history` and its `:h` alias distinct from the `h` key.
  `Command::refresh` supplies `:refresh` and `:r` for loadable targets.
- **[Tables](crates/myr/docs/reference/tables.md).** Multi-selection defaults
  on. Copy includes hidden marks and falls back to the focused row.
  `multi_select: false` clears marks and visual selection. Preserve hidden
  marked rows when calling `TableSession::replace`. The host decides which
  actions can affect multiple rows.
- **[Flow](crates/myr/docs/reference/flow.md).** Use stable node IDs for
  expansion, focus and activation. `split_out` supports diversions before
  the pool. Clicking an already focused group toggles it. Copy preserves
  full labels and values even when clipped.

### Fixes

- The form prompt recognizes `:q` and `:quit` exactly, preventing a fuzzy
  match on `:wq` from saving changes when the user asked to quit.
- Text editing keeps the cursor on a grapheme boundary after a deletion.
  A paste containing only ignored characters leaves mixed fields unassigned.
- The command picker keeps a visible match across refreshes. A click on the
  input line no longer selects the result beneath it.
- Cancelling a file filter after a directory change cannot restore old rows.
- Scoped configuration edits preserve separators around framework fields.
  A title-only pane patch keeps inherited widget settings, including arrays
  and scalars. Reloads discard results superseded during validation.
- A floating editor status of 126 or 127 retains the draft for recovery
  because the launcher might have failed before the editor started.

### Developer tools

- The [guide](crates/myr/docs/guide.md) shows how to
  [share a table model](crates/myr/docs/reference/tables.md#share-a-model-between-views)
  and [keep panes accessible after a resize](crates/myr/docs/recipes/omitted-panes.md).
- The [starter](crates/myr/docs/getting-started.md) uses the public API.
  Layout, language, terminal and editor components can be used separately.
- Editor parsing recovers from partial input while runtime validation stays
  strict. The CLI and server support comment-preserving formatting and
  catalog-based explanations of settings. The server reloads a changed
  catalog on the next message and drops stale completions on a failed reload.
- Neovim provides help and health checks. [Source checks](docs/artifact-checks.md)
  cover the committed Neovim runtime, its revision and file hashes.
