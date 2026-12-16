<details>
<summary>Table of Contents</summary>

- [Quickstart](#quickstart)
- [Build with Myr](#build-with-myr)
- [Configure with .myr](#configure-with-myr)
- [Explore the demos](#explore-the-demos)
- [Contribute](#contribute)
- [License](#license)

</details>

![Myr API workbench with requests, JSON response, latency chart, settings form, and diagnostics.](docs/assets/showcase.png)

<div align="center">

[![Rust 1.90+](https://img.shields.io/badge/Rust-1.90%2B-ce6f49)](Cargo.toml)
[![API experimental](https://img.shields.io/badge/API-experimental-b79aef)](docs/releases.md)

[User guide](crates/myr/docs/guide.md) ·
[Concepts](crates/myr/docs/architecture.md) ·
[Configuration](crates/myr/docs/layout.md) ·
[Themes & colors](crates/myr/docs/reference/palettes.md) ·
[Demos](crates/myr/docs/playground.md) ·
[Changes](CHANGELOG.md) ·
[Contributing](CONTRIBUTING.md)

</div>

**Myr** is a Rust framework for **modal, highly configurable terminal apps**.
Built on [Ratatui](https://github.com/ratatui/ratatui), it brings Vim-style interaction
modes to widgets, panes, and screens. Apps can expose layouts and settings through
`.myr` files, letting users rearrange screens and customize panes and widgets with
live reload. Your application owns its data and decides what user actions mean.

## Quickstart

**Build a profile editor in your own Rust app.** Change Ada's team, apply the
edit with `:w`, then switch themes by adding one line to a `.myr` file.

Use an interactive terminal with **Rust 1.90+**, Cargo and Git. You can start
without a Myr checkout.

<details>
<summary>Get Rust and Git with Nix (optional)</summary>

With flakes enabled, enter this shell and run the steps below inside it.

```sh
nix develop 'git+https://github.com/erikkrieg/myr.git?ref=main#app'
```

</details>

Create a new Rust app.

```sh
cargo new hello-myr
cd hello-myr
```

Append this table to `Cargo.toml`. The only feature you need is `layout-config`.

```toml
[dependencies.myr]
git = "https://github.com/erikkrieg/myr.git"
branch = "main"
default-features = false
features = ["layout-config"]
```

Create `src/app.myr` to put one pane on the home screen.

```text
pane profile {
  title: 'profile',
  border: true,
}
screen home [profile]
```

Expand the program below and replace `src/main.rs` with it. The form matches
the [starter example](crates/myr/examples/starter/main.rs). Myr handles editing,
and your app keeps the saved values in memory.

<details>
<summary><strong>Complete src/main.rs</strong></summary>

```rust
use myr::{
    button::Button,
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers},
    focus::{Kind, Mode, PaneId},
    form::{Field, Form, FormSession},
    keys::Action,
    layout::{self, Overrides, PaneCatalog, PaneSpec, ResolvedScreen},
    pane::{Footer, Presentation},
    ratatui::{Frame, layout::Size, widgets::Paragraph},
    terminal::{self, Application},
    theme::{Role, Theme},
};
use std::{error::Error, time::Instant};

const PROFILE: PaneId = PaneId("profile");
const NAME: PaneId = PaneId("name");
const TEAM: PaneId = PaneId("team");
const APPLY: PaneId = PaneId("apply");

struct App {
    theme: Theme,
    screen: ResolvedScreen,
    form: FormSession,
    saved: String,
    quit: bool,
}

impl App {
    fn definition() -> Result<layout::ApplicationDefinition, Box<dyn Error>> {
        let catalog = PaneCatalog::new(vec![PaneSpec {
            name: "profile".to_owned().into(),
            id: PROFILE,
            kind: Kind::Display,
            minimum: Size::new(28, 12),
            widget: Default::default(),
            defaults: Default::default(),
        }])?;
        Ok(layout::parse("app.myr", include_str!("app.myr"))?.application(&catalog)?)
    }

    fn new() -> Result<Self, Box<dyn Error>> {
        let config = Self::definition()?.resolve(&Overrides::default())?;
        let form = Form::new(vec![
            Field::new(NAME, "name", "Ada"),
            Field::new(TEAM, "team", "platform"),
        ])?
        .with_submit(Button::new(APPLY, "apply", 'a')?)?;
        Ok(Self {
            theme: config.theme(std::env::var_os("NO_COLOR").is_none()),
            screen: config.screen("home").ok_or("Missing home screen")?.clone(),
            form: FormSession::new(form, APPLY, 'a')?,
            saved: "Saved: Ada · platform".into(),
            quit: false,
        })
    }
}

impl Application for App {
    fn theme(&self) -> Theme {
        self.theme
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let theme = self.theme;
        let Ok(targets) = self.screen.layout().select(area.as_size()).targets(area) else {
            frame.render_widget(Paragraph::new("Resize to at least 28 × 12"), area);
            return;
        };
        for target in targets {
            Presentation {
                area: target.area,
                screen: area,
                focused: true,
                active: true,
                theme,
            }
            .pane(self.screen.pane(target.id).unwrap())
            .title_right(theme.line(self.form.mode().label(), Role::Muted))
            .footer(Footer::new(self.saved.as_str()))
            .with_widget(&mut self.form)
            .draw(frame, target.area, theme);
        }
    }

    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if (key.code == KeyCode::Char('q') && self.form.mode() == Mode::Normal)
                    || (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
                {
                    self.quit = true;
                } else if let Some(action) = self.form.key(key, Instant::now())
                    && matches!(
                        action,
                        Action::Custom("submit") | Action::Save | Action::SaveClose
                    )
                {
                    self.saved = format!(
                        "Saved: {} · {}",
                        self.form.form.value(NAME).unwrap(),
                        self.form.form.value(TEAM).unwrap()
                    );
                    self.form.form.mark_saved();
                    self.quit = action == Action::SaveClose;
                }
            }
            Event::Paste(text) => self.form.paste(&text),
            _ => return false,
        }
        true
    }

    fn finished(&self) -> bool {
        self.quit
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    terminal::run(&mut App::new()?)?;
    Ok(())
}
```

</details>

Run the editor from `hello-myr`.

```sh
cargo run
```

The **profile** pane opens in **NORMAL** mode with **name** focused. Its footer
shows **Saved: Ada · platform**.

| Try | What happens |
| --- | --- |
| `j`, then `i` | Focus **team**, then enter **INSERT** mode |
| `Ctrl-u`, then type `jupiter` | The team changes. The footer still says **platform** |
| `Esc` | Return to Normal mode, keeping the draft |
| `:w`, then `Enter` | Apply the draft. The footer becomes **Saved: Ada · jupiter** |
| `q` | Quit from Normal mode |

Add `app { theme: 'paper' }` as the first line of `src/app.myr` and run
`cargo run` again. With color enabled, look for a warm light background and a
purple border. The footer is back to **Saved: Ada · platform** after restarting.

[Your first Myr app](crates/myr/docs/getting-started.md) walks through the
mode changes, how the layout works and where your save logic belongs.

## Build with Myr

| Building block | Use it to… |
| --- | --- |
| [Modal interaction](crates/myr/docs/reference/interaction.md) | Navigate, select, and type through distinct interaction modes |
| [Widgets and panes](crates/myr/docs/concepts/widgets-and-panes.md) | Place tables, forms, charts, text, and custom Rust widgets on a screen |
| [Navigation](crates/myr/docs/concepts/navigation.md) | Open record screens, follow parent links, and revisit history |
| [Background work](crates/myr/docs/concepts/background-work.md) | Keep the UI responsive while your app loads and saves data |

> [!IMPORTANT]
> **Your app owns its data.** Myr handles presentation and interaction. Your app
> supplies models, queries, validation and persistence. Multiple panes can share
> one model.

Use the [guide index](crates/myr/docs/guide.md) to find an interaction, or
[generate the API reference](crates/myr/docs/guide.md#api-reference) for your dependency.
Check [compatibility](docs/releases.md) when updating your dependency.

## Configure with .myr

The quickstart embeds `.myr` as application defaults. JSON5 settings describe
the pane, and `[profile]` places it in a screen grid. Rust supplies the widget
and its behavior.

Apps can also load user overrides so people can rearrange screens and change
exposed settings while the app runs. Start with
[customizing the starter pane](crates/myr/docs/recipes/first-layout.md), then explore
[the language](crates/myr/docs/layout.md) and [live user configuration](crates/myr/docs/recipes/configuration.md).

[Neovim highlighting](docs/neovim.md) and a standalone [language server and formatter](docs/lsp.md)
are available for editing `.myr` files.

## Explore the demos

Try the workbench pictured above with Nix and flakes enabled.

```sh
nix run 'git+https://github.com/erikkrieg/myr.git?ref=main#demo-showcase'
```

The first run builds the demo if it is not cached. Demos use synthetic data.
The [demo guide](crates/myr/docs/playground.md) covers interactions and the
other available examples.

## Contribute

Start with the [contributor guide](CONTRIBUTING.md) and
[code of conduct](CODE_OF_CONDUCT.md). For questions, see [Support](SUPPORT.md).
To report a vulnerability, follow the [security policy](SECURITY.md).

To run the same profile editor from a source checkout, clone Myr and run the
[starter example](crates/myr/examples/starter).

```sh
git clone https://github.com/erikkrieg/myr.git
cd myr
cargo run --locked -p myr --no-default-features --features layout-config --example starter
```

[Development setup and tests](docs/contributing.md) ·
[Workspace map](docs/architecture.md) ·
[Dependency checks](docs/dependencies.md) ·
[Distribution maintenance](docs/distributions.md)

## License

Copyright © 2026 Erik Krieg. First-party code, examples and documentation use
`MIT OR Apache-2.0`. Choose the [MIT License](LICENSE-MIT) or
[Apache License 2.0](LICENSE-APACHE). [Third-party notices](THIRD_PARTY.md)
apply separately.
