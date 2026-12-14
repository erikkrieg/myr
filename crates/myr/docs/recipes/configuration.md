# Add user configuration

[Documentation](../guide.md) / Recipes / Configuration

<details>
<summary>Table of contents</summary>

- [Start with the runnable example](#start-with-the-runnable-example)
- [Register the available panes](#register-the-available-panes)
- [Expose application settings](#expose-application-settings)
- [Resolve before rendering](#resolve-before-rendering)
- [Route user-defined screens](#route-user-defined-screens)
- [Coordinate the config lifecycle](#coordinate-the-config-lifecycle)
- [Reload without losing a draft](#reload-without-losing-a-draft)
- [Place utility panes](#place-utility-panes)
- [Validate without starting the TUI](#validate-without-starting-the-tui)

</details>

**Ship app defaults in the binary; read user overrides from disk.** Both resolve
to the same layout model, whether their declarations started in Rust or `.myr`.

## Start with the runnable example

For your own app, first [build the configured starter app](../getting-started.md). To explore live overrides
without writing the reload integration yet, launch the packaged layout demo.
This requires Nix with flakes and SSH access to the private repository:

```sh
export MYR_FLAKE='git+ssh://git@github.com/erikkrieg/myr?ref=main'
nix run "$MYR_FLAKE#demo-layout" -- --user-config "$PWD/ui.myr"
```

In another editor, create `ui.myr` in that directory:

```text
pane table { title: 'my records' }
```

Save while the demo runs. Its table title changes to **my records**. Add an
unknown pane name to the `Overview` grid: the last good view stays active and the
demo displays a configuration error. Remove that invalid change and save to recover.

| Configuration | Lifetime | To see an edit |
| --- | --- | --- |
| App's embedded defaults | Part of its binary | Rebuild the app |
| `ui.myr` | User file read from disk | Save while the app runs |

<details>
<summary><strong>Other layout-demo launch options</strong></summary>

Append these after `--` in the launch command:

| Flag | Effect |
| --- | --- |
| `--no-user-config` | Use embedded defaults only |
| `--no-watch` | Reload only through `:reloadConfig` |
| `--rust-defaults` | Use the Rust composition instead of embedded declarations |
| `--help` | Show all options and default paths |

An explicit user file can also override `--rust-defaults`. Without a path, the demo
uses `myr-demo.myr` in the current working directory. `--config` aliases `--user-config`.

</details>

## Register the available panes

A `PaneCatalog` connects a stable name to a real widget contract:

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

Use `WidgetSettings::for_widget::<W>()` for a widget's typed contract, a Serde
decoder for another Rust type, or a custom decoder. `ResolvedWidgetSettings` retains
the decoded value and source options; call `configure` on the retained widget.

## Expose application settings

Add an `app` block to your embedded `app.myr`:

```text
app { startScreen: 'home', banner: 'My workspace' }
```

After registering the pane `catalog`, attach a contract for your custom keys.
This fragment uses a small Rust type and a decoder; it needs no Serde derive:

```rust
use myr::layout::{self, Options, SettingsContract};

struct Preferences { banner: String }

let definition = layout::parse("app.myr", include_str!("app.myr"))?
    .application(&catalog)?
    .with_app_settings(SettingsContract::new(
        Options::object([("banner", "My app".into())]),
        |values| Ok(Preferences {
            banner: values.get("banner")?.string()?.value,
        }),
    ));
```

Contract defaults sit below embedded values. The decoder receives only custom keys;
Myr validates and removes `startScreen`, `theme`, `themes`, and `floatingOverlay` first. Use
`SettingsContract::typed::<T>` for a Serde contract instead, or `SettingsContract::open` to retain untyped JSON5.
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

The names `table` and `notes` refer to panes registered by that app. Your application's
catalog determines which panes a user can place.

## Coordinate the config lifecycle

With `layout-config`, `ConfigRuntime` combines startup loading, a watcher, scoped
editing and a `ConfigSession`. App models and retained widgets stay in your host.

```rust,ignore
let mut config = ConfigRuntime::load(
    definition, Some(user_path),
    Some(WatchOptions { allow_initial_missing: true, ..Default::default() }),
    true,
)?;
// Report config.take_error() if startup used defaults after an invalid user file.
```

At each tick, call `config.poll(ready)` even while typing. Errors arrive immediately;
valid candidates wait until `ready` and the theme preview has closed. Choose `ready`
from your app's input, dialog and draft policy. Stage all host changes, then call
`config.publish(candidate)`. Rejecting a candidate leaves the published config and
palette intact. Use `config.session_mut()` in `ConfigView` and for framework drawing.

| Host hook | Runtime operation |
| --- | --- |
| Scoped edit command | `edit_command(command, screen_name, pane_name)` |
| Terminal editor handoff | `take_editor_request()` / `editor_finished(result)` |
| Explicit reload | `request_reload()` |
| Recoverable editor drafts | `with_editor(ConfigEditor::with_recovery(path))` |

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

With `ScreenSession`, prepare **every retained visit** before changing the active
screen. Include forward history, omitted panes and shared widgets.

1. Walk `router.history()`. Find each visit's screen in the candidate and call
   `screen.prepare_widget(id, &widget)?` for each concrete widget. This validates
   the instance and returns a typed settings reference borrowed from the candidate.
   Stage any fallible model or projection changes in the host.
2. Call `screens.refresh(&router, &candidate, setup)?` once. It installs focus,
   actions and key bindings on success. On any preparation or refresh error, drop
   the candidate. Pending keys, filters and the current palette stay intact.
3. Without navigating, pair the prepared values with the same visits in
   `router.screens_mut()`. Call `widget.configure(settings)` with the `Widget`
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

Use each utility widget's `spec` helper; app defaults and user overrides merge like
any other pane. `render_content` avoids a second border when the host draws the frame.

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
