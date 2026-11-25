# Myr

**Build terminal apps from widgets, panes, and screens. Let people arrange them.**

[Start here](crates/myr/docs/getting-started.md) ·
[Understand Myr](crates/myr/docs/architecture.md) ·
[Try the playground](crates/myr/docs/playground.md) ·
[Configure an app](crates/myr/docs/layout.md) ·
[Neovim](docs/neovim.md)

<details>
<summary>Table of contents</summary>

- [See it work](#see-it-work)
- [What you can build with](#what-you-can-build-with)
- [Use Myr in an app](#use-myr-in-an-app)
- [Find your next step](#find-your-next-step)

</details>

![The running Myr playground: a sortable table, text preview, and chart.](docs/assets/playground.png)

*Real terminal output, captured with synthetic records. [How this image is made](docs/assets/README.md).*

Myr is a Rust terminal UI framework built on Ratatui. It combines reusable widgets,
keyboard and mouse interaction, screen navigation, and a configurable layout.
The `.myr` language lets an app ship its layout defaults and users override them.

## See it work

From this checkout:

```sh
nix develop
just ui-playground
```

Open `?` for help. For editable layouts, run `just ui-layout`, then try
`:editScreenConfig`. It opens the active screen configuration in your editor;
valid saves update the user overrides and reload the UI.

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
