# Application catalogs for language tools

<details>
<summary>Table of contents</summary>

- [Export from your app](#export-from-your-app)
- [Describe application settings](#describe-application-settings)
- [Explain an override](#explain-an-override)
- [Connect an editor](#connect-an-editor)
- [Catalog compatibility](#catalog-compatibility)

</details>

Use a catalog to find out which file supplied a setting. The CLI and language
server read a snapshot of your app's compiled defaults, screens, panes and
descriptions without starting the TUI. The snapshot includes default values
and source locations. Keep personal data out of the defaults you export.

## Export from your app

[`App::run`](../crates/myr/docs/getting-started.md) already accepts two standalone commands.

| Command | What runs |
| --- | --- |
| `--check-config PATH` | Resolve the named override against compiled defaults and run the app’s settings decoders. |
| `--export-catalog PATH` | Write the defaults and constraints for the CLI and editor without running the decoders. |

For a custom startup, call `ConfigArgs::tools` before loading data or
starting the terminal. If you use `AppSession::start`, pass the same setup
function to `ConfigArgs::screen_tools` to check initial focus and key bindings
too. Both helpers leave ordinary arguments untouched and return `false`.

Pass either flag alone. For export, choose a new path in an existing directory. The path
need not be UTF-8. If a filename starts with a hyphen, write `./-name.json`.

To try the exporter separately, create a project with Rust 1.90 or later.

```sh
cargo new --bin banner-catalog
cd banner-catalog
```

Append this section to `Cargo.toml`.

```toml
[dependencies.myr]
git = "https://github.com/erikkrieg/myr.git"
branch = "main"
default-features = false
features = ["layout-config"]
```

Save the application default and screen in **`app.myr`** at the project root.

```text
app { banner: 'Activity' }
screen home [logs]
```

## Describe application settings

`banner` is an app-defined string. Its descriptor tells tools how to check
and describe it. The Rust decoder requires a string in `app.myr` or an override.
Myr already describes the [reserved application settings](../crates/myr/docs/layout.md#application-settings)
and rejects descriptors that redefine them.

Replace **`src/main.rs`** with this exporter. Register the descriptor with
the application settings. Export copies the descriptions and defaults
without running the app's decoders.

```rust
use myr::{
    focus::PaneId,
    layout::{self, ConfigArgs, Options, PaneCatalog, SettingsContract},
    layout::catalog::{Kind, Setting},
    logs::LogPane,
};

fn definition() -> Result<layout::ApplicationDefinition, layout::Error> {
    let panes = PaneCatalog::new(vec![LogPane::spec("logs", PaneId("logs"))])?;
    let settings = SettingsContract::new(Options::default(), |values| {
        Ok(values.get("banner")?.string()?.value)
    }).with_catalog_settings([
        Setting::new("banner", Kind::String, "Heading above the logs"),
    ]);
    let definition = layout::parse("app.myr", include_str!("../app.myr"))?
        .application(&panes)?
        .with_app_settings(settings);
    Ok(definition)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if ConfigArgs::tools(&mut args, "Log viewer", definition)? {
        return Ok(());
    }
    Err("Use --check-config PATH or --export-catalog PATH".into())
}
```

Use the same `with_catalog_settings` method on a pane's `WidgetSettings`.
`TableOptions::filter_sort_settings()` and `TextSettings::layout_settings()`
already describe `filtering`, `sorting` and `wrap`. Remove any manual export
steps that append these same keys. Each path can appear only once per scope.
For a custom table decoder, add `TableOptions::filter_sort_descriptors()`
alongside your own descriptors. For an integer, use
`.with_integer("rows", 20, 1..=100, "Rows per page")?` on the contract.
It sets the default and enforces the same bounds in the app and both tools.

Run the exporter in the project directory.

```sh
cargo run --quiet -- --export-catalog my-app.catalog.json
```

It creates `my-app.catalog.json` from the compiled defaults. If that file
already exists, the command fails and leaves it unchanged.

## Explain an override

Use [`myr-config`](lsp.md#install) on your PATH. Alternatively, with Nix
flakes enabled, replace `myr-config` in each command with
`nix run 'git+https://github.com/erikkrieg/myr.git?ref=main#myr-config' --`.

Create an empty **`ui.myr`** beside `app.myr`. Check the embedded value first.

```sh
myr-config check ui.myr --catalog my-app.catalog.json
myr-config explain ui.myr --catalog my-app.catalog.json --app --setting /banner
```

Look for `Activity`, layer `Application`, and source `app.myr`. Now save this
single line in **`ui.myr`** and repeat both commands without exporting again.

```text
app { banner: 'Welcome' }
```

The explanation should have these fields. The CLI returns JSON and encodes
`value` as JSON5 text, so the quotes around the string are part of the value.

```json
{
  "path": ["banner"],
  "value": "\"Welcome\"",
  "layer": "User",
  "source": {
    "name": "ui.myr",
    "bytes": { "start": 14, "end": 23 },
    "line": 1,
    "column": 15
  },
  "description": "Heading above the logs"
}
```

For a pane setting, replace `--app` with both `--screen` and `--pane`.

```sh
myr-config explain ui.myr --catalog my-app.catalog.json \
  --screen home --pane logs --setting /title
```

Rust paths are vectors of literal keys. In CLI paths, escape `/` as `~1` and
`~` as `~0`. Descriptors constrain declared paths by kind, optional string
choices and integer bounds. They leave undescribed custom keys open. The CLI cannot run your
[runtime app and widget decoders](../crates/myr/docs/recipes/configuration.md#expose-application-settings).

To try a new default, empty `ui.myr` again and change `Activity` to `Events`
in `app.myr`. The CLI still sees `Activity` in the old catalog. Rebuild and
export to a new path, then check that the new catalog reports `Events` from
`app.myr`.

```sh
cargo run --quiet -- --export-catalog events.catalog.json
myr-config explain ui.myr --catalog events.catalog.json --app --setting /banner
```

Re-export after changing the compiled screens, panes or descriptors too.

## Connect an editor

The server loads a catalog only when explicitly configured:

```lua
require('myr').setup({
  cmd = { 'myr-lsp', '--catalog', '/absolute/path/app.catalog.json' },
})
```

Re-export the catalog when application defaults change. The CLI reads it on
each invocation. The [language server](lsp.md) checks for a changed file
before handling each message. Restart the server if you change the path.

`Catalog::to_json` validates the exact export with the reader, including
the final newline in the 4 MiB limit. Unsupported versions, excessive
nesting and malformed catalogs fail with diagnostics. Keep generated
catalogs containing personal data out of version control.

With a catalog, the LSP completes startup screen names, inherited pane names
(including the screen `floating` list), and
declared application/widget settings, validates merged layout structure and
described value constraints, and shows setting provenance when hovering a value. Global pane overrides may affect
several screens, so hover labels each screen's effective value. Without a catalog,
syntax validation remains available and inherited pane references are not guessed
or rejected. `myr-config check` labels that distinction explicitly.

## Catalog compatibility

The current format is **version 7**. It includes bounded integers. Update
the CLI and LSP together and re-export with the matching app. Older catalogs
are rejected with a diagnostic identifying the required version.
