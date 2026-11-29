# Application catalogs for language tools

Tools never launch an application or load domain data to discover its settings.
An application explicitly exports a versioned, data-only catalog from its compiled
definitions with `ApplicationDefinition::tooling_catalog(name)?.to_json()`.
The schema records the shared model, defaults, source provenance and optional
application and per-pane documentation. Export is opt-in; the file can contain
app defaults, so choose its destination explicitly and exclude personal data from
those defaults.

## Export from your app

After constructing your `ApplicationDefinition`, export it from an explicit app
command. This fragment assumes `definition` is that compiled definition:

```rust
let mut catalog = definition.tooling_catalog("My app")?;
std::fs::write("my-app.catalog.json", catalog.to_json()?)?;
```

With [the config CLI installed](lsp.md#install), validate your user file against it:

```sh
myr-config check ui.myr --catalog my-app.catalog.json
```

For the `home` screen and `profile` pane from the [starter guide](../crates/myr/docs/getting-started.md):

```sh
myr-config explain ui.myr --catalog my-app.catalog.json --screen home --pane profile --setting /title
```

Setting paths use JSON Pointer escaping (`~1` for `/`, `~0` for `~`). In Rust,
metadata paths are vectors of literal object keys. Optional descriptors specify
help text, a value kind and string choices. They constrain only declared paths;
other arbitrary JSON5 values remain accepted. Catalogs do not execute widget
callbacks. Custom business validation still belongs to the running application.

## Describe application settings

`startScreen`, `theme`, and `themes` are described and validated by Myr. Add
metadata for your custom keys to `catalog.app_settings`; do not redefine these
framework keys:

```rust
catalog.app_settings.push(myr::layout::catalog::Setting {
    path: vec!["banner".into()],
    description: "Workspace heading; updates live".into(),
    kind: Some(myr::layout::catalog::Kind::String),
    choices: vec![],
});
```

Add descriptors before calling `to_json()` so they are included in the export.

Explain an application value without a screen or pane:

```sh
myr-config explain ui.myr --catalog my-app.catalog.json --app --setting /banner
```

The result includes its JSON5 value, winning `Application` or `User` layer, source,
and description. `--app` cannot be combined with `--screen` or `--pane`.

## Connect an editor

The server loads a catalog only when explicitly configured:

```lua
require('myr').setup({
  cmd = { 'myr-lsp', '--catalog', '/absolute/path/app.catalog.json' },
})
```

Catalogs are read at startup; re-export and restart the LSP after application
defaults change. They have a version and 4 MiB limit. Unknown versions and malformed
catalogs fail with diagnostics. Do not commit generated catalogs with personal data.

With a catalog, the LSP completes startup screen names, inherited pane names
(including the screen `floating` list), and
declared application/widget settings, validates merged layout structure and
described value constraints, and shows setting provenance when hovering a value. Global pane overrides may affect
several screens, so hover labels each screen's effective value. Without a catalog,
syntax validation remains available and inherited pane references are not guessed
or rejected. `myr-config check` labels that distinction explicitly.

## Catalog compatibility

The current format is **version 6**. It stores flat cells and terminal-size
variants. CLI and LSP readers reject older versions with a request to re-export;
they never silently drop old sizing or group data. Re-export the catalog with the
updated application and update the CLI/LSP together.
