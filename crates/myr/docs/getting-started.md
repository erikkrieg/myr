# Your first Myr app

[Documentation](guide.md) / Getting started

<details>
<summary>Table of contents</summary>

- [Before you start](#before-you-start)
- [1. Create your application](#1-create-your-application)
- [2. Define the pane and screen](#2-define-the-pane-and-screen)
- [3. Run the profile editor](#3-run-the-profile-editor)
- [4. Edit and apply a draft](#4-edit-and-apply-a-draft)
- [5. Try the Paper theme](#5-try-the-paper-theme)
- [Build on it](#build-on-it)

</details>

**Build a profile editor in your own Rust project.** Change Ada's team from
`platform` to `jupiter`. Watch the team field and the saved value in the
footer below. They'll match once you apply the draft.

![The profile editor in Insert mode. The team field says jupiter while the saved team is still platform.](../../../docs/assets/starter.png)

## Before you start

Start in a directory where you keep your projects. You need an interactive
terminal, Git and **Rust 1.90+** with Cargo. Check your version with
`rustc --version`. You can follow the whole tutorial without a Myr checkout.

<details>
<summary>Get Rust and Git with Nix (optional)</summary>

With flakes enabled, enter this shell and keep it open for the tutorial.

```sh
nix develop 'git+https://github.com/erikkrieg/myr.git?ref=main#app'
```

</details>

## 1. Create your application

```sh
cargo new hello-myr
cd hello-myr
```

Cargo creates `Cargo.toml` and `src/main.rs`. Append this table to the end of
`Cargo.toml`.

```toml
[dependencies.myr]
git = "https://github.com/erikkrieg/myr.git"
branch = "main"
default-features = false
features = ["layout-config"]
```

The only feature this app needs is `layout-config` to read `.myr` files. Myr
re-exports Ratatui and Crossterm, so you can use both through `myr`.

## 2. Define the pane and screen

The **pane** is the frame around the form. Create `src/app.myr` beside
`src/main.rs` to give the pane a title and a border.

```text
pane profile {
  title: 'profile',
  border: true,
}
screen home [profile]
```

The last line places `profile` in the only cell on the `home` screen. Keep those
two names the same in the file and in Rust.

## 3. Run the profile editor

Expand the program and replace all of `src/main.rs` with it. For now, look for
the two `Field::new` lines. They set the name and team you'll see at startup.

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

From `hello-myr`, run the app.

```sh
cargo run
```

Cargo fetches the dependencies, records the Myr revision in `Cargo.lock` and
builds the app. Look for **profile** on the border, **NORMAL** at the top right
and **Saved: Ada · platform** in the footer. The **name** field has focus.

If you see a resize message, enlarge the terminal to at least 28 columns and
12 rows. You can exit at any point with <kbd>Ctrl-c</kbd>.

## 4. Edit and apply a draft

1. Press <kbd>j</kbd> to move to **team**. In Normal mode, <kbd>j</kbd> moves
   down and <kbd>k</kbd> moves up.
2. Press <kbd>i</kbd>. The top right now says **INSERT**.
3. Press <kbd>Ctrl-u</kbd> to clear the team, then type `jupiter`. This time
   the `j` goes into the field. The footer still says **platform**.
4. Press <kbd>Esc</kbd>. You're back in **NORMAL** and the draft stays in place.
5. Type `:w`. Look for **COMMAND**, then press <kbd>Enter</kbd>. The footer
   now reads **Saved: Ada · jupiter**.
6. Press <kbd>q</kbd> in Normal mode to return to your shell.

`FormSession` keeps the draft while you edit. When it sends a save action,
the app updates `self.saved` and calls `mark_saved()`. That saves the values
in memory for this run.

> [!TIP]
> If `q` appears in a field, you're in Insert mode. Press <kbd>Esc</kbd> before
> quitting. In Normal mode you can also apply with <kbd>a</kbd> or focus the
> **apply** button and press <kbd>Enter</kbd>. Use `:wq` to apply and exit.

## 5. Try the Paper theme

Add `app { theme: 'paper' }` as the first line of `src/app.myr`, above
`pane profile`. Leave the pane and screen in place. Run `cargo run` again.

With color enabled, you should see a warm light background and a purple
border. The footer reads **Saved: Ada · platform** again. Restarting brings
back the initial field values.

If you use `NO_COLOR`, try changing `title` to `'contact card'` and rerun.
The border text changes even in monochrome. Keep the pane name `profile`.

<details>
<summary>How the configuration reaches the screen</summary>

1. `include_str!` embeds `app.myr` at compile time. Cargo rebuilds the app
   when you edit the file and run it again.
2. `PaneCatalog` connects `profile` to its Rust ID and minimum size. The app
   parses the file and resolves the screen and theme at startup.
3. `Application::theme` gives the terminal runner the background color.
   `draw` uses that same theme for the pane and its form.

</details>

## Build on it

| Add… | Read |
| --- | --- |
| Another color scheme | [Choose or create a theme](recipes/themes.md) |
| More pane settings and layout rules | [Customize the starter pane](recipes/first-layout.md) |
| A selectable, sortable table | [Tables](reference/tables.md) |
| Another screen and a record details route | [Navigation](concepts/navigation.md) |
| More field types and form actions | [Forms](reference/interaction.md#forms) |
| A save operation that takes time | [Background work](concepts/background-work.md) |
| User overrides that reload while running | [Configuration integration](recipes/configuration.md) |

Compare your app with the [starter source](../examples/starter/main.rs) or
[explore the demos](playground.md). To work on Myr itself, start with
[Contributing](../../../CONTRIBUTING.md).
