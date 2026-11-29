# Your first Myr app

[Documentation](guide.md) / Getting started

<details>
<summary>Table of contents</summary>

- [Before you start](#before-you-start)
- [1. Create your application](#1-create-your-application)
- [2. Define the pane and screen](#2-define-the-pane-and-screen)
- [3. Connect a form](#3-connect-a-form)
- [4. Navigate, edit, and apply](#4-navigate-edit-and-apply)
- [5. Customize the pane](#5-customize-the-pane)
- [Build on it](#build-on-it)

</details>

**Build a small profile editor in your own Rust project.** You will use Normal,
Insert, and Command modes, configure the pane in `.myr`, and handle the form's
save action in your application.

![Profile editor with the team field in Insert mode and saved values in the footer.](../../../docs/assets/starter.png)

## Before you start

You need basic Rust knowledge, an interactive terminal, and Rust 1.90 or later.
Myr is private; your GitHub SSH identity needs access to `erikkrieg/myr`.

The consumer Nix shell supplies Rust and Git. From the directory where you keep
your projects, run:

```sh
nix develop 'git+ssh://git@github.com/erikkrieg/myr?ref=main#app'
```

Nix needs flakes enabled. Keep this shell open for the tutorial; it does not
require a Myr checkout.

<details>
<summary><strong>Already have Rust?</strong></summary>

Skip Nix and tell Cargo to use Git's configured SSH authentication:

```sh
export CARGO_NET_GIT_FETCH_WITH_CLI=true
```

Check `rustc --version` reports 1.90 or later.

</details>

## 1. Create your application

```sh
cargo new hello-myr
cd hello-myr
```

Append the dependency to `Cargo.toml`:

```toml
[dependencies.myr]
git = "ssh://git@github.com/erikkrieg/myr.git"
branch = "main"
features = ["layout-config"]
```

`layout-config` enables parsing `.myr` files. Myr also re-exports the Ratatui and
Crossterm versions used by its API, so this example needs no other dependencies.
Cargo records the resolved commit from `main` in your app's `Cargo.lock`.

## 2. Define the pane and screen

Create `src/app.myr` beside `src/main.rs`:

```text
pane profile {
  title: 'profile',
  border: true,
}
screen home [profile]
```

| Part | Meaning |
| --- | --- |
| `pane profile` | Declares settings for the pane registered as `profile` in Rust |
| `title`, `border` | Control the pane's frame; the form supplies its content |
| `screen home [profile]` | Places that pane in a one-cell screen grid |

The settings block uses JSON5. The screen's bracketed grid describes where panes go.

## 3. Connect a form

Replace `src/main.rs` with this complete program:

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

| Part | Responsibility |
| --- | --- |
| `PaneCatalog` | Connects the file's `profile` name to a Rust pane ID and minimum size |
| `parse` → `resolve` | Reads the embedded configuration and resolves pane and screen settings |
| `Presentation` | Applies the pane settings and places the form inside its frame |
| `FormSession` | Retains the draft, field focus, mode, and built-in form commands |
| `App::saved` | Holds the applied value; your app decides what saving means |
| `terminal::run` | Runs the event loop and restores the terminal on exit |

## 4. Navigate, edit, and apply

```sh
cargo run
```

The first run fetches and builds dependencies. The **profile** pane opens in
**NORMAL** mode with **name** focused. The footer reads **Saved: Ada · platform**.

1. Press <kbd>j</kbd> to focus **team**, then <kbd>k</kbd> to return to **name**.
   In Normal mode, these keys navigate.
2. Press <kbd>j</kbd>, then <kbd>i</kbd>. The title now shows **INSERT**.
3. Press <kbd>Ctrl-u</kbd> to clear the team, then type `jupiter`.
   The `j` becomes text; focus stays in the input. The saved footer still says
   **platform** because these are draft edits.
4. Press <kbd>Esc</kbd> to leave Insert mode. The draft stays in the field.
5. Type `:w`, then press <kbd>Enter</kbd>. Myr opens its form command input and
   delivers a save action. The app applies the values, and the footer becomes
   **Saved: Ada · jupiter**.
6. Press <kbd>q</kbd> in Normal mode to exit. Your normal shell returns.

The **apply** button performs the same update: in Normal mode, press its
<kbd>a</kbd> shortcut, or move to it with <kbd>j</kbd> and press <kbd>Enter</kbd>.
`:wq` applies and exits. While typing in Insert mode, `q` is ordinary text.

> [!NOTE]
> This example applies values **in memory**. Restarting restores Ada and platform.
> Replace the save-action branch with your app's validation and persistence;
> [background work](concepts/background-work.md) keeps slow saves responsive.

<details>
<summary><strong>Troubleshooting the first run</strong></summary>

- If GitHub refuses the dependency fetch, check your SSH access to the private
  repository. Outside Nix, ensure `CARGO_NET_GIT_FETCH_WITH_CLI=true` is exported.
- If the app asks you to resize, enlarge the terminal to at least 28 columns and
  12 rows.
- <kbd>Ctrl-c</kbd> exits this app from any mode.

</details>

## 5. Customize the pane

After quitting, change the title in `src/app.myr`:

```diff
-  title: 'profile',
+  title: 'contact card',
```

Save, then run `cargo run` again. The border now says **contact card**; the fields
and modal interaction remain the same. The pane's name is still `profile`, so
Rust and the screen grid continue to refer to the same pane.

`include_str!` embeds these defaults in your binary. Changing this file requires
a rebuild. [User overrides and live reload](recipes/configuration.md) are a
separate integration you can add later.

## Build on it

| Add… | Read |
| --- | --- |
| More pane settings and layout rules | [Customize the starter pane](recipes/first-layout.md) |
| A selectable, sortable table | [Tables](reference/tables.md) |
| Another screen and a record details route | [Navigation](concepts/navigation.md) |
| More field types and form actions | [Forms](reference/interaction.md#forms) |
| User overrides that reload while running | [Configuration integration](recipes/configuration.md) |

[Explore the demos](playground.md) for optional hands-on examples. If you want to
change Myr itself, use the separate [contributor guide](../../../docs/contributing.md).
