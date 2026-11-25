# Myr

A Rust terminal UI framework, a declarative `.myr` configuration language, and
editor tooling. Applications consume a pinned Myr Git revision.

- `crates/myr`: widgets, panes, screens, routing, commands, forms, layout loading,
  scoped configuration editing, and the standalone playgrounds.
- `crates/myr-macros`: `Widget` derive support.
- `crates/myr-period`: application-independent date/period expressions.
- `crates/myr-layout`: shared declarative model, grid validation and layer resolution.
- `crates/myr-language`: `.myr` parser, source ranges and source-edit helpers.
- `crates/myr-lsp`: a standard Language Server Protocol server over stdio.
- `editors/neovim`: the Neovim plugin and optional embedded syntax assets.

Pane layout and configuration belong here. Domain models, widget-specific setting
contracts, persistence and application queries belong to the host application.
`.myr` embeds arbitrary JSON5 settings and declarative grids; it is not JSON5 alone.

Start with the [small app tutorial](crates/myr/docs/getting-started.md).

## Develop

Enter `nix develop` once, then use `just` to list commands. `just check` runs the
workspace checks and synthetic terminal/editor workflows. Cargo jobs are bounded
to two. Examples use synthetic data and disposable editor settings. Dependencies and targets stay local to this checkout.

```sh
nix develop
just ui-layout
just ui-playground
just build
```

## Consume

```toml
myr = { git = "https://github.com/erikkrieg/myr", rev = "<reviewed-commit>", features = ["derive", "layout-config"] }
```

The repository is private: Cargo/Git and Nix builds need authenticated access.
For coordinated local development, use a temporary Cargo source patch pointing
to your Myr checkout; never commit that machine-specific override.

[Framework API](crates/myr/README.md) ·
[Workspace architecture](docs/architecture.md) ·
[Language and configuration](crates/myr/docs/layout.md) ·
[Distributions](docs/distributions.md) · [Neovim setup](docs/neovim.md) · [LSP scope](docs/lsp.md)

[Application catalogs](docs/catalogs.md) · [Draft recovery](docs/config-recovery.md) ·
[Compatibility and releases](docs/releases.md) · [Measured workloads](docs/measurements.md)
