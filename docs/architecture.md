# Myr workspace architecture

`myr-layout` owns the declarative framework contract: screens, pane references,
grids, responsive conditions, arbitrary JSON5 settings, source provenance and
layer resolution. It has no terminal, widget, filesystem or LSP dependency.
`PaneCatalog` contains plain capabilities/defaults, without callbacks or domain data.

`myr-language` parses `.myr` source into `Document`, retaining original text and
source ranges for diagnostics and scoped edits. `Document::overrides` uses the
same `myr-layout` definitions that Rust callers construct directly. File reading
and syntax-aware source edits live here; application persistence does not.

`myr` binds the resolved model to registered widget implementations and typed
settings contracts. Its layout facade reexports shared definitions and wraps the
language document with host-aware resolution/editing. Terminal geometry, focus,
widget callbacks and application state stay outside the declarative model.
`PaneCatalog::model` exposes the renderer-independent catalog to other tooling.

`myr-lsp` depends on `myr-language` rather than `myr`. It uses source ranges to
implement editor services. App-specific settings remain opaque unless a host
provides their contract; the server does not invent widget schemas.

Layer order and grid replacement semantics are implemented once in `myr-layout`.
The language and runtime must not maintain separate resolver implementations.
A failed widget decode prevents publishing the complete runtime configuration.
See [framework architecture](../crates/myr/docs/architecture.md) for runtime ownership.

`editors/neovim` is the canonical editor runtime. Its tiny `myr-neovim` asset
crate lets config-enabled applications embed syntax files without paths outside
the Cargo package. The standalone plugin exports only editor runtime files.
The LSP executable is installed separately; neither editor installation nor
server execution needs the terminal framework.

Application tooling catalogs are explicit, versioned data snapshots of the shared
model plus optional setting metadata. They never contain widget callbacks. The
language CLI and LSP reuse model resolution; application-only validation remains
with the host. Undescribed JSON5 keys are not implicitly rejected.
