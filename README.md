<details>
<summary>Table of Contents</summary>

- [Quickstart](#quickstart)
- [What you can build with](#what-you-can-build-with)
- [Use Myr in an app](#use-myr-in-an-app)
- [Find your next step](#find-your-next-step)

</details>

![Myr API workbench with requests, JSON response, latency chart, settings form, and diagnostics.](docs/assets/showcase.png)

<div align="center">

[![Rust 1.90+](https://img.shields.io/badge/Rust-1.90%2B-ce6f49)](Cargo.toml)
[![Config .myr](https://img.shields.io/badge/config-.myr-b79aef)](crates/myr/docs/layout.md)
[![Neovim 0.11+](https://img.shields.io/badge/Neovim-0.11%2B-73ba82)](docs/neovim.md)

[Documentation](crates/myr/docs/guide.md) ·
[Architecture](crates/myr/docs/architecture.md) ·
[Examples](crates/myr/docs/playground.md) ·
[Configuration](crates/myr/docs/layout.md) ·
[Neovim](docs/neovim.md) ·
[Contributing](docs/testing.md)

</div>

**Myr** is a Rust terminal UI framework built on Ratatui. Compose tables, forms,
charts, and custom widgets into panes and screens. Ship a default layout in `.myr`
and let users make it their own, with live configuration and editor tooling.

## Quickstart

From this checkout:

```sh
nix develop
just ui-showcase
```

Use Tab to switch panes, `j/k` to select requests, and `i` to edit a settings field.
Pane-title mnemonics jump directly to a pane; `q` quits. The workbench uses local
fixtures and makes no network requests.

For the full interaction tour, run `just ui-playground`. For editable layouts, run
`just ui-layout`, then `:editScreenConfig` to edit and reload the active screen.

**Want the smallest possible app?** Follow the [starter tutorial](crates/myr/docs/getting-started.md).
It begins with one pane and shows how the Rust and `.myr` files fit together.

## What you can build with

| Building block | What it gives you | Learn more |
| --- | --- | --- |
| Widgets | Tables, forms, text, help, logs, commands—or your own Rust widget | [Widgets and panes](crates/myr/docs/concepts/widgets-and-panes.md) |
| Screens | Typed destinations, parameterized records, parent links, retained visit history | [Navigation](crates/myr/docs/concepts/navigation.md) |
| Configuration | Responsive grids, app-defined JSON5 settings, live user overrides | [The `.myr` language](crates/myr/docs/layout.md) |
| Editor tools | Validation, formatting, LSP services, and Neovim highlighting | [Editor setup](docs/neovim.md) · [LSP](docs/lsp.md) |

> [!IMPORTANT]
> **Your app owns its data.** Myr handles presentation and interaction; the app
> supplies models, queries, validation, and persistence. A pane is a place to show
> a widget, not a container that your data model must belong to.

## Use Myr in an app

```toml
myr = { git = "https://github.com/erikkrieg/myr", rev = "<reviewed-commit>", features = ["derive", "layout-config"] }
```

The repository is private; Git and Cargo need authenticated access. Pin a reviewed
revision: the API is still evolving. See [compatibility](docs/releases.md).

## Find your next step

| I want to… | Start here |
| --- | --- |
| Understand the framework before writing code | [Architecture, visually](crates/myr/docs/architecture.md) |
| Implement a particular interaction | [Guide index](crates/myr/docs/guide.md) |
| Understand a setting or override | [Configuration](crates/myr/docs/layout.md) · [catalogs](docs/catalogs.md) |
| Work on Myr itself | [Workspace map](docs/architecture.md) · [focused checks](docs/testing.md) |
| Install or distribute editor tools | [Neovim](docs/neovim.md) · [distributions](docs/distributions.md) |

Examples and tests use synthetic data and run independently of consumer applications.
