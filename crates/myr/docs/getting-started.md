# Your first Myr app

[Documentation](guide.md) / Getting started

<details>
<summary>Table of contents</summary>

- [1. Run it](#1-run-it)
- [2. Meet the two files](#2-meet-the-two-files)
- [3. Look inside the widget](#3-look-inside-the-widget)
- [4. Follow startup to the first frame](#4-follow-startup-to-the-first-frame)
- [Use it in your own crate](#use-it-in-your-own-crate)
- [Choose one next step](#choose-one-next-step)

</details>

**Make one widget appear in one pane, then change its title.** This walkthrough
uses the runnable starter, with no application database or personal configuration.

## 1. Run it

From the Myr checkout:

```sh
nix develop
cargo run --locked -p myr --features layout-config --example starter
```

You should see a pane titled **welcome**, containing **Hello from Myr**.
Press <kbd>q</kbd> or <kbd>Esc</kbd> to quit. Resize below 20 × 5 cells to see the
small-terminal message.

## 2. Meet the two files

| File | What you change there |
| --- | --- |
| [`main.rs`](../examples/starter/main.rs) | Widget behavior, app state, drawing, quit action |
| [`app.myr`](../examples/starter/app.myr) | Pane title and screen arrangement |

The layout file is deliberately small:

```text
pane greeting { title: "welcome" }
screen home [greeting]
```

Read it as: **“Give the greeting pane a title; put it on the home screen.”**
`greeting` is the registered pane name. `welcome` is the label a person sees.

> [!TIP]
> Change `welcome` to `hello`, quit, and run the command again. The title changes;
> the widget still says Hello from Myr. You've changed presentation without changing behavior.

The file is embedded with `include_str!`, so editing this app default requires a
rebuild. [User overrides](recipes/configuration.md) are separate files read at runtime.

## 3. Look inside the widget

This is the starter's widget implementation:

```rust
use myr::{
    Widget,
    ratatui::{Frame, widgets::Paragraph},
    theme::Role,
    widget::View,
};

struct Greeting(String);

impl Widget for Greeting {
    type Settings = ();
    type Message = std::convert::Infallible;

    fn render(&mut self, frame: &mut Frame, view: View) {
        frame.render_widget(
            Paragraph::new(view.theme.line(&self.0, Role::Text)),
            view.area,
        );
    }

    fn configure(&mut self, _: &()) {}
}
```

| Piece | Why it's here |
| --- | --- |
| `Greeting(String)` | Retains the text to display |
| `View::area` | The content rectangle after pane chrome takes its space |
| `Role::Text` | Uses the terminal's normal foreground through Myr's theme |
| `Settings = ()` | This widget exposes no settings of its own |
| `Message = Infallible` | This widget emits no actions |

The pane title still works: title is **pane appearance**, separate from the widget's settings.

## 4. Follow startup to the first frame

```mermaid
flowchart LR
    C[Register greeting] --> P[Parse embedded app.myr]
    P --> V[Resolve and validate]
    V --> T[Enter terminal]
    T --> D[Arrange pane and draw widget]
    classDef config fill:#203647,color:#d8f5ff,stroke:#81d4fa
    classDef view fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    class C,P,V config
    class T,D view
```

The starter's `App::definition` registers the pane's identity, minimum size, and
settings contract. `App::new` resolves the layout before entering the terminal.
`App::draw` selects geometry and draws the retained greeting through a pane.

`terminal::run` handles raw mode and terminal restoration. The app's `event` method
sets its finished flag when you press a quit key.

> [!IMPORTANT]
> Keep the widget in app state between frames. Applying configuration should preserve
> its interaction state; drawing should not fetch data or save anything.

## Use it in your own crate

Add the dependency, then copy the two starter files:

```toml
myr = { git = "https://github.com/erikkrieg/myr", rev = "<reviewed-commit>", features = ["layout-config"] }
```

The private repository requires Git access. Use a reviewed commit rather than a
moving branch; see [compatibility](../../../docs/releases.md).

## Choose one next step

| Add… | Read |
| --- | --- |
| A selectable, sortable list of records | [Tables](reference/tables.md) |
| Another screen and a record details route | [Navigation](concepts/navigation.md) |
| User-editable layout | [Configuration integration](recipes/configuration.md) |
| A form that saves app data | [Forms](reference/interaction.md#forms) |
| A slow query without freezing the UI | [Background work](concepts/background-work.md) |

The larger [playground](playground.md) demonstrates these interactions. Use it as a
reference for the feature you need, rather than copying its entire event loop.
