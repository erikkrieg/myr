# Add user configuration

[Documentation](../guide.md) / Recipes / Configuration

<details>
<summary>Table of contents</summary>

- [Start with the runnable example](#start-with-the-runnable-example)
- [Register the available panes](#register-the-available-panes)
- [Bind typed widget settings](#bind-typed-widget-settings)
- [Expose application settings](#expose-application-settings)
- [Resolve before rendering](#resolve-before-rendering)
- [Route user-defined screens](#route-user-defined-screens)
- [Coordinate the config lifecycle](#coordinate-the-config-lifecycle)
  - [Start a configured screen](#start-a-configured-screen)
  - [Start with a router](#start-with-a-router)
  - [Reload a configured application](#reload-a-configured-application)
  - [Manage updates yourself](#manage-updates-yourself)
- [Reload without losing a draft](#reload-without-losing-a-draft)
- [Place utility panes](#place-utility-panes)
- [Validate without starting the TUI](#validate-without-starting-the-tui)

</details>

**Ship app defaults in the binary; read user overrides from disk.** Both resolve
to the same layout model, whether their declarations started in Rust or `.myr`.

## Start with the runnable example

For your own app, [bind a typed setting](#bind-typed-widget-settings) or
[build the starter form](../getting-started.md). To explore live overrides
separately, launch the layout demo in an empty directory with Nix flakes enabled.

```sh
export MYR_FLAKE='git+https://github.com/erikkrieg/myr.git?ref=main'
nix run "$MYR_FLAKE#demo-layout" -- --user-config "$PWD/ui.myr"
```

Create `ui.myr` in that directory while the demo runs.

```text
pane table { title: 'my records' }
```

Save to change the table title to **my records**. Add `screen Overview [unknown]`
and save again. The demo displays a configuration error and keeps the last good
view. Remove the invalid line and save to recover. Press `q` in Normal mode to quit.

| Configuration | Lifetime | To see an edit |
| --- | --- | --- |
| App's embedded defaults | Part of its binary | Rebuild the app |
| `ui.myr` | User file read from disk | Save while the app runs |

<details>
<summary><strong>Other layout-demo launch options</strong></summary>

Choose options after `--` in the launch command.

| Flag | Effect |
| --- | --- |
| `--no-user-config` | Replace `--user-config PATH` to use embedded defaults only |
| `--no-watch` | Reload only through `:reloadConfig` |
| `--rust-defaults` | Use the Rust composition instead of embedded declarations |
| `--help` | Show all options and default paths |

An explicit user file can also override `--rust-defaults`. Without a path, the demo
uses `myr-demo.myr` in the current working directory. `--config` aliases `--user-config`.

</details>

## Register the available panes

Use `PaneSpec::new` to register each pane under its ID. For example, a
document list and a text preview can share the same minimum size but
accept different settings.

```rust
use myr::{
    focus::{Kind, PaneId},
    layout::{PaneCatalog, PaneSpec},
    render::Size,
    table::TableOptions,
    text::TextSettings,
};

fn main() -> Result<(), myr::layout::Error> {
    let minimum = Size::new(24, 6);
    let panes = PaneCatalog::with_utilities(
        PaneId("help"),
        PaneId("commands"),
        [
            PaneSpec::new(PaneId("documents"), Kind::Rows, minimum)
                .with_settings(TableOptions::default().filter_sort_settings()),
            PaneSpec::new(PaneId("preview"), Kind::Display, minimum)
                .with_settings(TextSettings::default().layout_settings()),
        ],
    )?;
    assert_eq!(panes.iter().count(), 4);
    Ok(())
}
```

Use `PaneCatalog::new(vec![...])` when you only need your own panes.
To give a pane a different layout name, set `spec.name` before registering
it. The catalog checks names and IDs for duplicates across all the panes.

| Field | Purpose |
| --- | --- |
| Name | Case-sensitive identifier used by grids/settings |
| `PaneId` | Stable identity used by focus and input |
| `Kind` | Interaction capabilities, not the widget implementation |
| Minimum size | Required outer size, in terminal cells |
| Widget settings | Defaults and a decoder for the final merged JSON5 |
| Pane defaults | Appearance such as title and border |

Names must be nonempty; `app`, `pane`, `screen`, and `empty` are reserved case-insensitively.
Myr owns both the names and the `PaneId` values `themes` and `panes`.
Both application constructors add these panes automatically. To supply presentation
defaults in Rust, reuse `ThemePicker::spec()` or `PaneChooser::spec()` and change
its `defaults`. `PaneCatalog::new` rejects a conflicting name, ID, kind, minimum
size or widget contract and identifies both registrations.

Register hidden and floating panes too. Widget validators are pure/thread-safe and
run for resolved settings even when a pane is absent from the current grid.

By default, `PaneSpec::new` accepts no widget-specific keys and leaves
presentation defaults unchanged. Pass a decoder to `with_settings` to
expose options. With `layout-config`, you can decode
a separate Serde type using `WidgetSettings::typed::<T>(defaults)`.
`WidgetSettings::new` accepts a custom decoder.

In the example, `documents` accepts `filtering` and `sorting`. Set fields such
as `activate` in Rust before calling `filter_sort_settings()`. The `preview`
pane accepts only a boolean `wrap`, which defaults to `true`. Use
`TextSettings { wrap: false }.layout_settings()` to start with wrapping off.

## Bind typed widget settings

Use `WidgetSettings::for_widget` when you want to decode a widget's settings
with Serde. This example uses the same `wrap` preference as the text helper
above. It reads the user file once and prints the result without opening a
terminal UI. Create a new project with Rust 1.90 or later.

```sh
cargo new --bin profile-settings
cd profile-settings
```

Append this section to `Cargo.toml`. Only `layout-config` is
needed. Myr supplies the Serde implementation for `TextView`'s `TextSettings`.

```toml
[dependencies.myr]
git = "https://github.com/erikkrieg/myr.git"
branch = "main"
default-features = false
features = ["layout-config"]
```

At the project root, save the embedded screen in **`app.myr`**.

```text
screen home { backToParent: false } [profile]
```

Save the user's preference in **`ui.myr`** beside it.

```text
pane profile { wrap: false }
```

Replace **`src/main.rs`** with this program.

```rust
use myr::{
    focus::{Kind, PaneId},
    layout::{self, Options, PaneCatalog, PaneSpec, WidgetSettings},
    render::Size,
    scroll::ScrollState,
    text::{TextSettings, TextView},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let id = PaneId("profile");
    let defaults = Options::object([("wrap", true.into())]);
    let profile = PaneSpec::new(id, Kind::Display, Size::new(20, 3))
        .with_settings(WidgetSettings::for_widget::<TextView<'_>>(defaults));
    let panes = PaneCatalog::new(vec![profile])?;
    let definition = layout::parse("app.myr", include_str!("../app.myr"))?
        .application(&panes)?;
    let user = layout::read("ui.myr")?;
    let configuration = definition.resolve(&user.overrides)?;
    let screen = configuration.screen("home").ok_or("Missing home")?;
    let settings = &screen.pane(id).ok_or("Missing profile")?.widget;
    let decoded = settings.get::<TextSettings>().ok_or("Expected TextSettings")?;
    let mut scroll = ScrollState::default();
    let mut profile = TextView::new(&[], &mut scroll);
    settings.configure(&mut profile)?;
    assert_eq!(profile.settings.wrap, decoded.wrap);
    println!("wrap = {}", profile.settings.wrap);
    Ok(())
}
```

Run `cargo run --quiet`. You should see `wrap = false`. Empty `ui.myr` and run
again to see the Rust default, `wrap = true`. Try `pane profile { wrap: 'no' }`.
The string is valid JSON5, but `resolve` rejects it before `configure` runs.
Restore the boolean to recover. This widget also rejects unknown keys.

For your own `W: Widget`, pass an `Options` object to
`WidgetSettings::for_widget::<W>(defaults)`. Use `Options::default()` for an
empty object. `W::Settings` must implement
`serde::de::DeserializeOwned + Send + Sync + 'static`. To derive `Deserialize`
on your own type, add `serde` with its `derive` feature. Myr's `derive` feature
is for widget delegation.

## Expose application settings

To add an application preference, keep the screen in `app.myr` and add this block.

```text
app { startScreen: 'home', banner: 'My workspace' }
```

In the example above, insert this fragment in `main` after creating
`definition` and before calling `resolve`. This decoder needs no Serde derive.

```rust,ignore
use myr::layout::SettingsContract;

struct Preferences { banner: String }

let definition = definition.with_app_settings(SettingsContract::new(
    Options::object([("banner", "My app".into())]),
    |values| Ok(Preferences {
        banner: values.get("banner")?.string()?.value,
    }),
));
```

Contract defaults sit below embedded values. Myr validates and removes the
[reserved application settings](../layout.md#application-settings) before
passing custom keys to the decoder. Use `SettingsContract::typed::<T>(defaults)`
for a Serde contract or `SettingsContract::open(defaults)` to retain untyped JSON5.
Without registration, application settings remain open. Existing widget contracts
use the same machinery through the `WidgetSettings` alias.

After resolving, read `configuration.app().custom.get::<Preferences>()` to obtain
the typed settings. All app and widget decoding succeeds before a candidate is
returned. Decoders must be pure and thread-safe; models and I/O remain in the host.

At startup, use `configuration.start_screen()` to choose the initial route, with
your usual fallback when it returns `None`. Do this only when creating the first
visit. A live reload may update stored `startScreen` without moving the current
screen or altering history. See [Themes](themes.md#connect-themes-to-your-app) for
applying the active palette and refreshing cached styling.

**Try both policies in the layout demo:**

```text
app { startScreen: 'Spans', banner: 'My workspace' }
```

Launch with this user override to open **Spans**. While it runs, change `banner`:
the heading updates live. Changing `startScreen` to `'Table only'` takes effect on
the next launch. Filters, selection, and retained visits survive a valid reload.

## Resolve before rendering

```text
Rust pane catalog + embedded app.myr
                ↓
       ApplicationDefinition
                + user overrides
                ↓
      complete validated configuration
                ↓
    host stages widget updates → publish
```

`layout::parse(...).application(&catalog)` combines Rust widget defaults with the
embedded pane defaults and complete app screens. Each app screen needs a grid;
the embedded application does not implicitly inherit the Rust screen catalog.
Then `ApplicationDefinition::resolve` applies user overrides.

For Rust-only construction, use `ScreenSpec` and validated grids without enabling
`layout-config`. `Layout::arrange` supplies targets and focus recovery. Select a
variant using terminal size, then arrange it into the available content rectangle.

> [!IMPORTANT]
> Clear stale focus and row hit areas before arranging. On `TooSmall`, show a useful
> resize message; don't leave invisible panes clickable.

## Route user-defined screens

The layout example routes configured screen names as owned strings. A host can use
one screen definition with a name parameter while keeping the full route as its
identity. Each visit retains independent view state; configuration owns neither the
underlying models nor a second navigation history.

In the demo, add this to your `ui.myr`, save, then run `:go My overview`:

```text
screen 'My overview' [table notes]
```

The names `table` and `notes` refer to panes registered by that app.
`:goto My overview` is the compatibility spelling of the same command.
[Route-aware commands](../concepts/navigation.md#use-one-path-for-new-visits)
are an app integration choice.

## Coordinate the config lifecycle

With `layout-config`, `ConfigRuntime` combines startup loading, a watcher, scoped
editing and a `ConfigSession`. App models and retained widgets stay in your host.

### Start a configured screen

Use `AppSession::start` for a [configured app](input-routing.md#use-the-configured-defaults)
without a router. Pass your embedded definition, the optional user file and
the same Help and Commands IDs you [registered](#register-the-available-panes).

```rust,ignore
use myr::{
    actions::ActionCatalog,
    layout::{ConfigArgs, ResolvedScreen, ScreenSetup},
    terminal::{self, AppSession},
};

fn screen_setup(_: &ResolvedScreen, has_path: bool) -> Result<ScreenSetup, String> {
    let actions = ActionCatalog::configured(has_path);
    Ok(ScreenSetup::standard(actions)?.focus(DOCUMENTS))
}

let mut config = ConfigArgs::new("notes");
let mut args = std::env::args_os().skip(1);
while let Some(arg) = args.next() {
    if !config.consume(&arg, &mut args)? {
        return Err(format!("Unknown argument {arg:?}").into());
    }
}
let (ui, screens) = AppSession::start(
    definition, config.path, HELP, COMMANDS, screen_setup,
)?;
let mut app = App { ui, screens, widgets };
terminal::run(&mut app)?;
```

*Startup fragment for an app that implements `ConfiguredApplication`.
Supply your pane IDs, definition, widgets and any extra flags.*

Myr opens `app.startScreen`. With a single screen you can omit this setting.
With multiple screens, set it explicitly. If the preferred pane cannot take
focus, Myr picks the first focusable pane and uses it as the return target
for Help and Commands.

Before entering the terminal, `terminal::run` uses your `controls()`
selector to check every widget on the initial screen, including size variants
and closed floats, before applying settings. A settings type mismatch stops
startup. If the user file is invalid, the app starts with
the embedded defaults and receives the diagnostic through `on_config_error`.
Its default implementation stores the message in `AppSession`. You can
[show the error](input-routing.md#show-an-application-error) in your header
or footer.

`ConfigArgs` looks for `notes/ui.myr` under `$XDG_CONFIG_HOME` or
`$HOME/.config`. The last `--config PATH` or `--no-config` wins. File paths
stay as OS strings. Your app decides whether to read unrelated files.
`AppSession::start` uses `ConfigRuntime::watched`, which honors `NO_COLOR`
and watches an initially missing file for creation.
Without a path it uses embedded defaults and starts no watcher.
For manual reloads, custom timing or explicit color, pass a runtime from
`ConfigRuntime::load` to `AppSession::start_with_runtime`.

To switch between configured layouts without recording visits, call
`app.ui.switch_screen(&mut app.screens, "inspector", None, &mut app.widgets)?`.
`None` uses the initial focus from the registered setup. Pass `Some(DETAILS)`
to request a specific pane on this transition. Myr reads
the named screen from the active configuration and opens the preferred pane
even when a narrow terminal puts it in a float. The previous screen and its
float stay active if setup or widget validation fails. Finish any pointer
gesture or external editor request before switching. For a manually constructed
`ScreenSession::standalone`, pass a one-off setup to `switch_screen_with`.

### Start with a router

Choose the first [destination](../concepts/navigation.md#give-destinations-stable-identities)
in your app. For example, a document path on the command line can take
precedence over `runtime.configuration().start_screen()`. Pass the runtime
and your router by value to `AppSession::start_with_router`.

```rust,ignore
use myr::{layout::ConfigRuntime, screen::Router, terminal::AppSession};

let runtime = ConfigRuntime::watched(definition, config.path)?;
let router = Router::new(first_route, &catalog)?;
let (ui, screens) = AppSession::start_with_router(
    runtime, router, HELP, COMMANDS,
    |_, screen, has_path| screen_setup(screen, has_path),
)?;
```

This fragment reuses the setup function above. Use the closure's first
argument if the route determines the actions or preferred pane. Myr uses
the current visit, keeps Back and Forward history intact, and sends Help
and Commands back to the pane that received focus.

Keep `ui` and `screens` in your app. The `RoutedSession` owns the router.
Read the current visit through `screens.current()`. Myr calls your registered
setup with the proposed route before navigation and with the current route
on reload. The binding closure can borrow other app fields for just this
transition. This fragment assumes each
visit's state implements [`PaneWidgets`](input-routing.md#route-a-configured-screen).

```rust,ignore
let moved = self.ui.navigate(
    &mut self.screens, navigation, &self.catalog,
    |_, state, settings| settings.configure(state),
)?;
```

Pass a `ScreenNavigation::Goto(route)`, `Back`, `Forward` or `Jump(id)`.
If you keep some widgets outside the visit, build your selector from the
destination and those shared widgets inside the last closure. Return
`settings.configure(selector)` as the final step. Wait until `moved` is
true before releasing resources or requesting new data. A failed load,
setup or settings check leaves focus and both directions of history intact.
Use `ScreenNavigation::Visit(route)` for a fresh visit even to the same
destination, for example to follow a link back to the top of a document.

### Reload a configured application

Keep the `AppSession` and `ScreenSession` returned by startup. Myr reuses
the setup function and widget selector. It keeps the current screen even if
`startScreen` changes. Most apps need no reload code.

`terminal::run` checks for changes before each `on_tick`. Background work
runs even when a reload requested a redraw. Valid changes wait for text
input and theme preview to finish. Return `false` from `ready_for_config`
to extend that wait, for example during video playback. Errors still reach
`on_config_error` immediately.

Use `prepare_config` to check app constraints and stage owned values.
For example, a monitor might change its sampling interval. Read the new
interval from your decoded settings, then return a closure that applies it.

```rust,ignore
fn prepare_config(
    &self,
    candidate: &layout::Configuration,
) -> Result<impl FnOnce(&mut Self) + use<>, layout::Error> {
    let options = &candidate.app().custom;
    let interval = options.get::<Settings>()
        .ok_or_else(|| options.values.error("Expected monitor settings"))?
        .interval;
    Ok(move |app: &mut Self| app.sampler.set_interval(interval))
}
```

*Method fragment inside `impl ConfiguredApplication for App`. The app
registers a `Settings` decoder with a copyable interval. The sampler's
`set_interval` method accepts the validated interval without failing.*

For a routed app, call `self.screens.prepare_inactive(candidate, prepare)?`
inside this hook. For each other visit, `prepare` receives its state and
resolved screen and returns an update to that state. Move the result into
your closure and call it with `&mut app.screens`. Myr binds the current
visit through `controls()`. Return the same widget type for each pane
during validation and application.

Myr finishes all checks before ending a captured gesture. It installs the
active widgets, focus and bindings, publishes the configuration and runs
your update before calling `on_config_applied`. A rejection leaves the
previous settings and gesture in place. Use `app.apply_config(candidate)?`
for an explicit change, such as a temporary theme.

### Manage updates yourself

For tests or your own event loop, import `myr::terminal::Application`,
call `app.initialize()?` before drawing and use `app.tick(now)` on each
tick. A configured app automatically polls for settings in this method.
Use a raw `Application` with `ConfigRuntime` for full control of publication.

When using `ConfigRuntime` directly, call `config.poll(ready)` even while
typing. Errors arrive immediately. Valid candidates wait until `ready` and
the theme preview has closed. Choose `ready`
from your app's input, dialog and draft policy. Stage all host changes, then call
`config.publish(candidate)`. Rejecting a candidate leaves the published config and
palette intact. Use `config.session_mut()` in `ConfigView` and for framework drawing.

Use these `ConfigRuntime` methods in your host.

- **Scoped edits.** Call `edit_command` with `command`, `screen_name` and
  `pane_name`, in that order.
- **Terminal editor.** Hand the request from `take_editor_request()` to the
  terminal runtime. Pass the result back with `editor_finished(result)`.
- **Explicit reload.** Call `request_reload()`.
- **Draft recovery.** Before the first edit, pass
  `ConfigEditor::with_recovery(path)` to `with_editor`.

No path means ephemeral configuration. `watch: None` disables the worker; use
`WatchOptions { poll_interval: None, .. }` for manual reload without automatic reads.
The lower-level components remain available for custom lifecycles.

A theme/editor save validates against the registered settings contracts before
writing. Additional host validation happens when applying the resulting candidate;
rejecting it retains the last good runtime state but does not undo the saved file.
Put pure validation into the registered contracts whenever possible.

## Reload without losing a draft

`ConfigWatcher` receives an explicit path, app definition, and options. A worker
reads, parses, and resolves candidates; the host consumes `take_update` on its event loop.

| Watcher behavior | Default / contract |
| --- | --- |
| Poll / debounce | 100 ms polling; 200 ms stable content |
| Change detection | Content, not timestamp; reopens paths for atomic editor saves |
| Pending result | Latest complete `Reload` or sourced error; one-result mailbox |
| Terminal output | None |
| Failure | Host keeps the last good configuration |
| Manual reload | `request_reload` bypasses debounce |
| `poll_interval: None` | Initial read plus manual requests only |
| Shutdown | Drop disconnects requests; no blocking join on current file I/O |

`allow_initial_missing` defaults to false. Opt in to inherit defaults until an
optional user file has existed once. Later deletion is an error, not an instruction
to reset the app. Recreating the file resumes reload.

With `RoutedSession`, prepare **every retained visit** before changing the active
screen. Include forward history, omitted panes and shared widgets.

1. Walk `screens.history()`. Find each visit's screen in the candidate and call
   `screen.prepare_widget(id, &widget)?` for each concrete widget. This validates
   the instance and returns a typed settings reference borrowed from the candidate.
   Stage any fallible model or projection changes in the host.
2. Call `screens.refresh(&candidate, setup)?` once. It installs focus,
   actions and key bindings on success. On any preparation or refresh error, drop
   the candidate. Pending keys, filters and the current palette stay intact.
3. Without navigating, pair the prepared values with the same visits in
   `screens.states_mut()`. Call `widget.configure(settings)` with the `Widget`
   trait in scope, apply shared settings and call `config.publish(candidate)`.

For a type-erased `WidgetRef`, use `pane.widget.validate(&view)` during preparation.
Keep the same underlying widget for `pane.widget.configure(&mut view)` and stage
any adapter-specific checks before refreshing the screen.

<details>
<summary><strong>How the layout example reconciles existing visits</strong></summary>

| Change | Example policy |
| --- | --- |
| Move/resize pane | Preserve filter, selected ID, marks, focus, and scroll; clamp geometry |
| Change `app.banner` | Update the heading live |
| Change `app.startScreen` | Keep the current visit; use the new screen on next launch |
| Change configured sort | Reorder while retaining selected identity |
| Hide then restore pane | Retain and restore widget state |
| Remove user-defined screen | Remove the destination from `:go`; keep existing history visits with last layout |
| Restore screen name | Update retained visits |
| Valid edit during input/dialog | Defer until the interaction closes; keep latest candidate |
| Invalid edit | Show error immediately; `:configErrors` opens details |

Reload never navigates, adds history, or saves/discards a domain draft. Other hosts
may choose different removed-screen policies, while protecting drafts and writes.

</details>

## Place utility panes

```text
pane help { floating: {position: 'center', width: 90, height: 26} }
pane logs { floating: {position: 'bottom', height: 12} }
screen overview [table help]
```

Grid placement takes priority. Opening Help focuses its fixed instance here;
opening Logs uses floating defaults. A pane without its required record context
shows an empty state.

| Floating position | Sizing |
| --- | --- |
| `center` | Positive width/height, clamped to available space |
| `bottom` | Full width, configured height |
| `fill` | Full available area |

Use [`PaneCatalog::with_utilities`](#register-the-available-panes) to register
both utilities using their pane IDs as layout names.
Use individual `spec` helpers for other names or just one utility.
`render_content` avoids a second border when the host draws the frame.

## Validate without starting the TUI

```sh
nix run "$MYR_FLAKE#demo-layout" -- --check --user-config "$PWD/ui.myr"
```

`ApplicationDefinition::validate_file` uses the same catalog, merge rules, and app/widget
decoders as reload. It returns the document, warnings, and resolved configuration.
It reads no domain models and writes no files. An explicitly requested missing
file fails; warnings alone do not fail validation.

The standalone [config CLI and LSP](../../../../docs/lsp.md) can use an exported
[application catalog](../../../../docs/catalogs.md) for app-aware tooling.

**Next:** [Scoped editor buffers](editing-config.md).
