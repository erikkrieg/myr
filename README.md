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

**Myr** is a Rust framework for **modal, configurable terminal apps** built on
[Ratatui](https://github.com/ratatui/ratatui). Widgets share Vim-style controls
for moving, selecting and editing. Users can rearrange panes, switch themes
and change settings live in a `.myr` file. Your app owns the data and decides
when to save.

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
    Widget,
    button::Button,
    focus::{Kind, Mode, PaneId},
    form::{Field, Form, FormSession},
    keys::Action,
    layout::{self, Overrides, PaneCatalog, PaneSpec, ResolvedScreen},
    pane::{Footer, Presentation},
    render::{Frame, Paragraph, Size},
    terminal::Program,
    theme::{Role, Theme},
    widget::Event,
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
}

impl App {
    fn definition() -> Result<layout::ApplicationDefinition, Box<dyn Error>> {
        let profile = PaneSpec::new(PROFILE, Kind::Display, Size::new(28, 12));
        let catalog = PaneCatalog::new(vec![profile])?;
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
        })
    }
}

impl Program for App {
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

    fn mode(&self) -> Mode {
        self.form.mode()
    }

    fn update(&mut self, event: Event, now: Instant) -> Option<Action> {
        let action = self.form.event(event, now).message()?;
        if matches!(action, myr::form::SUBMIT | Action::Save | Action::SaveClose) {
            self.saved = format!(
                "Saved: {} · {}",
                self.form.form.value(NAME).unwrap(),
                self.form.form.value(TEAM).unwrap()
            );
            self.form.form.mark_saved();
        }
        Some(action)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    App::new()?.run()?;
    Ok(())
}
```

</details>

Run the editor from `hello-myr`.

```sh
cargo run
```

Use at least 28 columns and 12 rows. The **profile** pane opens in **NORMAL**
mode with **name** focused. Its footer shows **Saved: Ada · platform**.

| Try | What happens |
| --- | --- |
| `j`, then `i` | Focus **team**, then enter **INSERT** mode |
| `Ctrl-u`, then type `jupiter` | The team changes. The footer still says **platform** |
| `Esc` | Return to Normal mode, keeping the draft |
| `:w`, then `Enter` | Apply the draft. The footer becomes **Saved: Ada · jupiter** |
| `q` | Quit from Normal mode |

You can type `q` in a field. `Program` checks the form's mode before quitting.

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
| [Optional graphics](crates/myr/docs/ui-styling.md#optional-kitty-graphics) | Pair terminal text with images from your renderer, a 2D canvas or a 3D scene |
| [Navigation](crates/myr/docs/concepts/navigation.md) | Open record screens, follow parent links, and revisit history |
| [Background work](crates/myr/docs/concepts/background-work.md) | Keep the UI responsive while your app loads and saves data |

Next, [add a table beside the form](crates/myr/docs/tutorials/directory.md)
or [choose an application interface](crates/myr/docs/guide.md#choose-an-application-interface).

## Configure with .myr

In the quickstart, `[profile]` puts the pane on the home screen. The JSON5
block sets its title and border. [Change the frame](crates/myr/docs/recipes/first-layout.md)
and rebuild to see how embedded defaults work.

For changes while the app runs, [load a user override](crates/myr/docs/recipes/configuration.md).
Rust defines the available widgets and settings. The
[layout language](crates/myr/docs/layout.md) describes where panes fit as
the terminal changes size.

[Neovim highlighting](docs/neovim.md) and a standalone [language server and formatter](docs/lsp.md)
are available for editing `.myr` files.

## Explore the demos

Try the workbench pictured above with Nix and flakes enabled.

```sh
nix run 'git+https://github.com/erikkrieg/myr.git?ref=main#demo-showcase'
```

The [five packaged demos](crates/myr/docs/playground.md) use synthetic data.
For larger examples, [watch the Myr apps tour](https://github.com/erikkrieg/myr-apps)
or [browse all seven apps](https://github.com/erikkrieg/myr-apps#choose-an-app).

## Contribute

See [Contributing](CONTRIBUTING.md) and [development setup](docs/contributing.md)
to run examples and checks from a checkout. Follow the
[code of conduct](CODE_OF_CONDUCT.md). For questions, see [Support](SUPPORT.md).
Report vulnerabilities through the [security policy](SECURITY.md).

## License

Copyright © 2026 Erik Krieg. First-party code, examples and documentation use
`MIT OR Apache-2.0`. Choose the [MIT License](LICENSE-MIT) or
[Apache License 2.0](LICENSE-APACHE). [Third-party notices](THIRD_PARTY.md)
apply separately.
