# Add user configuration

[Documentation](../guide.md) / Recipes / Configuration

<details>
<summary>Table of contents</summary>

- [Start with the runnable example](#start-with-the-runnable-example)
- [Register the available panes](#register-the-available-panes)
- [Resolve before rendering](#resolve-before-rendering)
- [Route user-defined screens](#route-user-defined-screens)
- [Reload without losing a draft](#reload-without-losing-a-draft)
- [Place utility panes](#place-utility-panes)
- [Validate without starting the TUI](#validate-without-starting-the-tui)

</details>

**Ship app defaults in the binary; read user overrides from disk.** Both resolve
to the same layout model, whether their declarations started in Rust or `.myr`.

## Start with the runnable example

Inside the development shell:

```sh
just ui-layout
```

| File | Lifetime | To see an edit |
| --- | --- | --- |
| [`app.myr`](../../examples/layout/app.myr) | Embedded with `include_str!` | Rebuild / run again |
| [`user.myr`](../../examples/layout/user.myr) | Read from disk | Save while the example runs |

Try changing a title in `user.myr`. Then introduce an invalid pane name: the last
good view stays active and the example displays a configuration error. Fix the
name and save again to recover.

Useful flags:

```sh
just ui-layout --no-user-config
just ui-layout --user-config /tmp/user.myr
just ui-layout --no-watch
just ui-layout --rust-defaults
```

`--no-watch` still permits `:reloadConfig`. `--rust-defaults` uses the Rust
composition instead of the default files; an explicit user file can still override
it. `--config` is an alias for `--user-config`; `--help` prints actual default paths.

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

Names must be nonempty; `pane`, `screen`, and `empty` are reserved case-insensitively.
Register hidden and floating panes too. Widget validators are pure/thread-safe and
run for resolved settings even when a pane is absent from the current grid.

Use `WidgetSettings::for_widget::<W>()` for a widget's typed contract, a Serde
decoder for another Rust type, or a custom decoder. `ResolvedWidgetSettings` retains
the decoded value and source options; call `configure` on the retained widget.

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

Try `just ui-layout --user-config crates/myr/examples/layout/example.myr`, then
`:goto My overview` to visit a screen added by the user file.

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

The host must stage **all** dependent widget changes before swapping the active
configuration. The watcher never owns models, drafts, widgets, or the router.

<details>
<summary><strong>How the layout example reconciles existing visits</strong></summary>

| Change | Example policy |
| --- | --- |
| Move/resize pane | Preserve filter, selected ID, marks, focus, and scroll; clamp geometry |
| Change configured sort | Reorder while retaining selected identity |
| Hide then restore pane | Retain and restore widget state |
| Remove user-defined screen | Remove new goto destination; keep existing history visits with last layout |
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
just ui-layout --check --user-config /tmp/user.myr
```

`ApplicationDefinition::validate_file` uses the same catalog, merge rules, and widget
decoders as reload. It returns the document, warnings, and resolved configuration.
It reads no domain models and writes no files. An explicitly requested missing
file fails; warnings alone do not fail validation.

The standalone [config CLI and LSP](../../../../docs/lsp.md) can use an exported
[application catalog](../../../../docs/catalogs.md) for app-aware tooling.

**Next:** [Scoped editor buffers](editing-config.md).
