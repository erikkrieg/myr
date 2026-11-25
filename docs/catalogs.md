# Application catalogs for language tools

Tools never launch an application or load domain data to discover its settings.
An application explicitly exports a versioned, data-only catalog from its compiled
definitions with `ApplicationDefinition::tooling_catalog(name)?.to_json()`.
The schema records the shared model, defaults, source provenance and optional
per-pane documentation. Export is opt-in; the file can contain app defaults, so
choose its destination explicitly and exclude personal data from those defaults.

## Export from your app

After constructing your `ApplicationDefinition`, export it from an explicit app
command. This fragment assumes `definition` is that compiled definition:

```rust
let catalog = definition.tooling_catalog("My app")?;
std::fs::write("my-app.catalog.json", catalog.to_json()?)?;
```

With [the config CLI installed](lsp.md#install), validate your user file against it:

```sh
myr-config check ui.myr --catalog my-app.catalog.json
```

For the `home` screen and `greeting` pane from the [first-layout guide](../crates/myr/docs/recipes/first-layout.md):

```sh
myr-config explain ui.myr --catalog my-app.catalog.json --screen home --pane greeting --setting /title
```

Setting paths use JSON Pointer escaping (`~1` for `/`, `~0` for `~`). In Rust,
metadata paths are vectors of literal object keys. Optional descriptors specify
help text, a value kind and string choices. They constrain only declared paths;
other arbitrary JSON5 values remain accepted. Catalogs do not execute widget
callbacks. Custom business validation still belongs to the running application.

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

With a catalog, the LSP completes inherited pane names and declared widget
settings, validates merged layout structure and described value constraints, and
shows setting provenance when hovering a value. Global pane overrides may affect
several screens, so hover labels each screen's effective value. Without a catalog,
syntax validation remains available and inherited pane references are not guessed
or rejected. `myr-config check` labels that distinction explicitly.
