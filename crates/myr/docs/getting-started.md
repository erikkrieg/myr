# Your first Myr app

[Documentation](guide.md) / Getting started

<details>
<summary>Table of contents</summary>

- [Before you start](#before-you-start)
- [1. Run the starter](#1-run-the-starter)
- [2. Rename the pane](#2-rename-the-pane)
- [3. Change the greeting](#3-change-the-greeting)
- [4. Run your changes](#4-run-your-changes)
- [Build on this](#build-on-this)

</details>

**Run one pane, then change its title and content.** You'll edit a `.myr` layout
and a Rust widget, seeing which part of the UI each controls.

## Before you start

Use a Myr checkout and Nix with flakes enabled. If you need the repository,
follow the [README quickstart](../../../README.md#quickstart) through `nix develop`.
Basic Rust knowledge is enough; the starter has no database or personal configuration.

Run all commands from the repository root. If you haven't entered its development
shell yet, run `nix develop` once. Keep that shell open for the exercise.

## 1. Run the starter

```sh
cargo run --locked -p myr --features layout-config --example starter
```

You should see **welcome** on the pane border and **Hello from Myr** inside it.
Press <kbd>q</kbd> or <kbd>Esc</kbd> to return to your shell before editing.

If the terminal says **Resize to at least 20 × 5**, enlarge it. You don't need to
restart the app.

## 2. Rename the pane

Open [`crates/myr/examples/starter/app.myr`](../examples/starter/app.myr).
Change only the title, leaving the pane and screen names intact:

```text
pane greeting { title: "hello" }
screen home [greeting]
```

`greeting` identifies the pane; `hello` is its visible label. The `home` screen
places that pane in its grid.

## 3. Change the greeting

Open [`crates/myr/examples/starter/main.rs`](../examples/starter/main.rs).
In `App::new`, replace the greeting's text:

```diff
- greeting: Greeting("Hello from Myr".into()),
+ greeting: Greeting("My first widget".into()),
```

The `Greeting` widget owns this text. Its `render` method draws the text into the
content area provided by its pane.

## 4. Run your changes

Save both files and run the same command again:

```sh
cargo run --locked -p myr --features layout-config --example starter
```

| Part of the pane | Before | Now |
| --- | --- | --- |
| Border title | welcome | **hello** |
| Widget content | Hello from Myr | **My first widget** |

The title comes from `app.myr`; the content comes from `Greeting` in Rust.
Both changed, while the pane identity and screen arrangement stayed the same.

> [!NOTE]
> The starter embeds `app.myr` with `include_str!`, so these edits require a rebuild.
> [User overrides](recipes/configuration.md) are separate files read at runtime;
> the layout example demonstrates applying those edits live.

**Still seeing the old values?** Save both files, quit the running app, and rerun
`cargo run` from the repository root. Check that you edited the `starter` example.

To reset the exercise, quit and change the title back to `welcome` and the greeting
back to `Hello from Myr`. Run the command again to see the original pane.

<details>
<summary><strong>How the starter draws the pane</strong></summary>

| Stage | What happens |
| --- | --- |
| `App::definition` | Registers the pane identity, minimum size, and settings contract; parses `app.myr` |
| `App::new` | Resolves the configuration and retains the `Greeting` widget |
| `App::draw` | Arranges the pane and draws the widget in its content area |
| `terminal::run` | Runs the event loop and restores the terminal when the app exits |

The app's `event` method sets its finished flag for <kbd>q</kbd> or <kbd>Esc</kbd>.
The widget itself has no input actions:

```rust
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

This excerpt uses the imports from [the complete starter](../examples/starter/main.rs).
`Settings = ()` means no widget-specific settings; `Message = Infallible` means
no emitted messages. Pane appearance, such as `title`, is separate.

`view.area` is the rectangle left for content after the pane's border and padding.
`Role::Text` selects the theme's normal foreground. Keep the widget in app state
between frames so configuration and redraws preserve any interaction state.
Drawing should not fetch or save data.

For the wider model, see [Widgets and panes](concepts/widgets-and-panes.md).

</details>

## Build on this

To use the starter in your own crate, [add Myr to your dependencies](../../../README.md#use-myr-in-an-app),
copy `main.rs` to `src/main.rs`, and put `app.myr` beside it. The relative
`include_str!` path expects those two files together.

| Add… | Read |
| --- | --- |
| A selectable, sortable list of records | [Tables](reference/tables.md) |
| Another screen and a record details route | [Navigation](concepts/navigation.md) |
| User-editable layout | [Configuration integration](recipes/configuration.md) |
| A form that saves app data | [Forms](reference/interaction.md#forms) |
| A slow query without freezing the UI | [Background work](concepts/background-work.md) |

Explore the [playground](playground.md) when you want to try those interactions.
