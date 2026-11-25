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
[![API experimental](https://img.shields.io/badge/API-experimental-b79aef)](docs/releases.md)
[![Neovim 0.11+](https://img.shields.io/badge/Neovim-0.11%2B-73ba82)](docs/neovim.md)

[Documentation](crates/myr/docs/guide.md) ·
[Architecture](crates/myr/docs/architecture.md) ·
[Examples](crates/myr/docs/playground.md) ·
[Configuration](crates/myr/docs/layout.md) ·
[Neovim](docs/neovim.md) ·
[Contributing](docs/testing.md)

</div>

**Myr** helps Rust developers build terminal apps from widgets, panes, and screens.
Built on [Ratatui](https://github.com/ratatui/ratatui), it provides shared interaction
and layout components while your app owns its data. Ship a default `.myr` layout;
let users rearrange panes and edit settings without rebuilding the app.

## Quickstart

You need **Git access to this private repository** and **Nix with flakes enabled**.
The development shell supplies Rust and `just`.

```sh
git clone https://github.com/erikkrieg/myr.git
cd myr
nix develop
just ui-showcase
```

Already in a checkout? Start at `nix develop`.

The **API workbench** opens with requests, a highlighted response, a latency chart,
settings, and diagnostics. Try these three actions:

| Try | What changes |
| --- | --- |
| <kbd>j</kbd> / <kbd>k</kbd> in requests | The selected request and its response |
| <kbd>Tab</kbd> / <kbd>Shift</kbd>+<kbd>Tab</kbd> | The focused pane |
| <kbd>e</kbd>, then <kbd>i</kbd> | Focus request settings and edit the selected field |

Press <kbd>Esc</kbd> to leave input mode, then <kbd>q</kbd> to quit.
The workbench uses local fixtures and makes no network requests.

> [!TIP]
> **Build something smaller first:** [Your first Myr app](crates/myr/docs/getting-started.md)
> walks through changing one pane and its widget.

For more interactions, run `just ui-playground` and open <kbd>?</kbd> help.
For live configuration, run `just ui-layout` and enter `:editScreenConfig`.

## What you can build with

| Building block | Use it to… |
| --- | --- |
| [Widgets and panes](crates/myr/docs/concepts/widgets-and-panes.md) | Place tables, forms, charts, text, and custom Rust widgets on a screen |
| [Navigation](crates/myr/docs/concepts/navigation.md) | Open record screens, follow parent links, and revisit history |
| [Configuration](crates/myr/docs/layout.md) | Arrange responsive grids and expose app-defined JSON5 settings |
| [Editor tools](docs/neovim.md) | Highlight, validate, and format `.myr` files, with [LSP support](docs/lsp.md) |

> [!IMPORTANT]
> **Your app owns its data.** Myr handles presentation and interaction; the app
> supplies models, queries, validation, and persistence. Multiple panes can share
> one model.

## Use Myr in an app

The API is experimental. Replace `REVIEWED_COMMIT` with a commit you have reviewed,
then add this to your `Cargo.toml`:

```toml
[dependencies.myr]
git = "https://github.com/erikkrieg/myr"
rev = "REVIEWED_COMMIT"
features = ["layout-config"]
```

`layout-config` enables `.myr` files. Add `derive` to use `#[derive(Widget)]` for
widget wrappers. Cargo needs authenticated Git access; see [compatibility](docs/releases.md)
when choosing a revision.

## Find your next step

| I want to… | Start here |
| --- | --- |
| Understand the framework before writing code | [Architecture, visually](crates/myr/docs/architecture.md) |
| Implement a particular interaction | [Guide index](crates/myr/docs/guide.md) |
| Understand a setting or override | [Configuration](crates/myr/docs/layout.md) · [catalogs](docs/catalogs.md) |
| Work on Myr itself | [Workspace map](docs/architecture.md) · [focused checks](docs/testing.md) |
| Install or distribute editor tools | [Neovim](docs/neovim.md) · [distributions](docs/distributions.md) |

Examples and tests use synthetic data and run independently of consumer applications.
