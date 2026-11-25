<details>
<summary>Table of Contents</summary>

- [Quickstart](#quickstart)
- [Build with Myr](#build-with-myr)
- [Configure with .myr](#configure-with-myr)
- [Explore the demos](#explore-the-demos)
- [Contribute](#contribute)

</details>

![Myr API workbench with requests, JSON response, latency chart, settings form, and diagnostics.](docs/assets/showcase.png)

<div align="center">

[![Rust 1.90+](https://img.shields.io/badge/Rust-1.90%2B-ce6f49)](Cargo.toml)
[![API experimental](https://img.shields.io/badge/API-experimental-b79aef)](docs/releases.md)

[User guide](crates/myr/docs/guide.md) ·
[Concepts](crates/myr/docs/architecture.md) ·
[Configuration](crates/myr/docs/layout.md) ·
[Demos](crates/myr/docs/playground.md) ·
[Contributing](docs/contributing.md)

</div>

**Myr** is a Rust framework for **modal, highly configurable terminal apps**.
Built on [Ratatui](https://github.com/ratatui/ratatui), it brings Vim-style interaction
modes to widgets, panes, and screens. Apps can expose layouts and settings through
`.myr` files, letting users rearrange screens and customize panes and widgets with
live reload. Your application owns its data and decides what user actions mean.

## Quickstart

**Build a TUI in your own application.** You need Rust 1.90+ and an interactive
terminal. Myr is currently private: your GitHub SSH identity must have access to
`erikkrieg/myr`.

For a Nix-provided Rust toolchain, enter the consumer shell from any directory:

```sh
nix develop 'git+ssh://git@github.com/erikkrieg/myr?ref=main#app'
```

This requires Nix with flakes enabled. It provides Rust and Git without a Myr
checkout. If you already have Rust, skip the shell and run
`export CARGO_NET_GIT_FETCH_WITH_CLI=true` so Cargo uses your configured SSH authentication.

Create your application:

```sh
cargo new hello-myr
cd hello-myr
```

Add Myr from `main` to `Cargo.toml`:

```toml
[dependencies.myr]
git = "ssh://git@github.com/erikkrieg/myr.git"
branch = "main"
```

Replace `src/main.rs` with this complete application:

```rust
use myr::{
    crossterm::event::{Event, KeyCode, KeyEventKind},
    pane::Pane,
    ratatui::{Frame, widgets::Paragraph},
    terminal::{self, Application},
    theme::Theme,
    widget::{Draw, View},
};

struct App {
    quit: bool,
}

impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        Pane::new("hello")
            .focused(true)
            .with_widget(Draw(|frame: &mut Frame, view: View| {
                frame.render_widget(Paragraph::new("Hello from Myr"), view.area);
            }))
            .draw(frame, frame.area(), Theme::new(true));
    }

    fn event(&mut self, event: Event) -> bool {
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
            && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
        {
            self.quit = true;
        }
        false
    }

    fn finished(&self) -> bool {
        self.quit
    }
}

fn main() -> std::io::Result<()> {
    terminal::run(&mut App { quit: false })
}
```

Run it:

```sh
cargo run
```

A pane titled **hello** displays **Hello from Myr**. Press <kbd>q</kbd> or
<kbd>Esc</kbd> to quit and return to your terminal. This app needs no `.myr` file;
its pane is defined in Rust.

**Continue:** [Your first Myr app](crates/myr/docs/getting-started.md) explains the
pieces and shows how to change the content, then add file-based layout.

## Build with Myr

| Building block | Use it to… |
| --- | --- |
| [Modal interaction](crates/myr/docs/reference/interaction.md) | Navigate, select, and type through distinct interaction modes |
| [Widgets and panes](crates/myr/docs/concepts/widgets-and-panes.md) | Place tables, forms, charts, text, and custom Rust widgets on a screen |
| [Navigation](crates/myr/docs/concepts/navigation.md) | Open record screens, follow parent links, and revisit history |
| [Background work](crates/myr/docs/concepts/background-work.md) | Keep the UI responsive while your app loads and saves data |

> [!IMPORTANT]
> **Your app owns its data.** Myr handles presentation and interaction; your app
> supplies models, queries, validation, and persistence. Multiple panes can share
> one model.

Use the [guide index](crates/myr/docs/guide.md) to find an interaction, or
[generate the API reference](crates/myr/docs/guide.md#api-reference) for your dependency.
Check [compatibility](docs/releases.md) when updating your dependency.

## Configure with .myr

Enable the `layout-config` feature to define panes and screen arrangements in `.myr`:

```text
pane greeting { title: 'hello' }
screen home [greeting]
```

Your app registers the `greeting` pane and supplies its widget. It can embed this
file as its defaults and load user overrides separately. Start with
[a complete configured app](crates/myr/docs/recipes/first-layout.md), then explore
[the language](crates/myr/docs/layout.md) and [live user configuration](crates/myr/docs/recipes/configuration.md).

[Neovim highlighting](docs/neovim.md) and a standalone [language server and formatter](docs/lsp.md)
are available for editing `.myr` files.

## Explore the demos

Try the workbench pictured above without a manual checkout:

```sh
nix run 'git+ssh://git@github.com/erikkrieg/myr?ref=main#demo-showcase'
```

The first run builds the demo if it is not cached. Demos use synthetic data and
are optional; [the demo guide](crates/myr/docs/playground.md) covers interactions
and the other available examples.

## Contribute

Working on Myr itself? The [contributor guide](docs/contributing.md) covers the
source checkout, development shell, `just` commands, examples, and focused tests.
See the [workspace map](docs/architecture.md) for package boundaries and
[distribution maintenance](docs/distributions.md) for releases and editor packaging.
