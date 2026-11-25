# Your first Myr app

[Documentation](guide.md) / Getting started

<details>
<summary>Table of contents</summary>

- [Before you start](#before-you-start)
- [1. Create your application](#1-create-your-application)
- [2. Draw a pane](#2-draw-a-pane)
- [3. Run it](#3-run-it)
- [4. Change the title and content](#4-change-the-title-and-content)
- [Add a layout file](#add-a-layout-file)

</details>

**Build a terminal app in your own Rust project.** By the end, you will have a
pane with a title and content, a working quit action, and a place to add your own UI.

## Before you start

You need basic Rust knowledge, an interactive terminal, and Rust 1.90 or later.
Myr is private; your GitHub SSH identity needs access to `erikkrieg/myr`.

The consumer Nix shell supplies Rust and Git. From the directory where you keep
your projects, run:

```sh
nix develop 'git+ssh://git@github.com/erikkrieg/myr?rev=5423b25273a187a0717c38236673341749156523#app'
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
rev = "5423b25273a187a0717c38236673341749156523"
```

The revision keeps this tutorial on a known API. Myr is experimental; review the
[compatibility notes](../../../docs/releases.md) when updating it.

## 2. Draw a pane

Replace `src/main.rs` with this complete program:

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

No `.myr` file or extra crate is needed yet. Myr re-exports the Ratatui and
Crossterm versions used by its API.

| Part | Responsibility |
| --- | --- |
| `App` | Retains your application state; here, just whether to quit |
| `Pane` | Draws the title, border, padding, and focus style |
| `Draw` | Adapts a drawing closure into a widget |
| `view.area` | Gives the widget its content rectangle, inside the pane |
| `Application::event` | Decides what input means in your app |
| `terminal::run` | Runs the event loop and restores the terminal on exit |

The closure draws a Ratatui paragraph. Later, you can replace it with a retained
Myr widget that handles its own input and settings.

## 3. Run it

```sh
cargo run
```

The first run fetches and builds dependencies. In the TUI, the border says
**hello** and the content says **Hello from Myr**. Press <kbd>q</kbd> or
<kbd>Esc</kbd> to exit; your normal shell should return.

> [!TIP]
> If GitHub refuses the dependency fetch, check that your SSH identity can access
> the private repository. If you skipped Nix, ensure
> `CARGO_NET_GIT_FETCH_WITH_CLI=true` is exported in this shell.

## 4. Change the title and content

After quitting, change these two lines in `src/main.rs`:

```diff
-        Pane::new("hello")
+        Pane::new("my app")
```

```diff
-                frame.render_widget(Paragraph::new("Hello from Myr"), view.area);
+                frame.render_widget(Paragraph::new("My first widget"), view.area);
```

Save, then run `cargo run` again. The border now says **my app**, and the content
says **My first widget**. The pane controls its frame; the widget controls what
appears inside it.

## Add a layout file

Keep this project for [adding an embedded `.myr` layout](recipes/first-layout.md).
That guide moves the pane title and screen arrangement into a file while your
Rust code continues to supply the widget.

| Add… | Read |
| --- | --- |
| A selectable, sortable table | [Tables](reference/tables.md) |
| Another screen and a record details route | [Navigation](concepts/navigation.md) |
| User overrides that reload while running | [Configuration integration](recipes/configuration.md) |
| A form that saves app data | [Forms](reference/interaction.md#forms) |
| A slow query without freezing the UI | [Background work](concepts/background-work.md) |

[Explore the demos](playground.md) for optional hands-on examples. If you want to
change Myr itself, use the separate [contributor guide](../../../docs/contributing.md).
