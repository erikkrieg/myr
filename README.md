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
edit with `:w`, then switch themes while the app is running.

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

Replace `src/main.rs` with this [complete example](crates/myr/examples/starter/main.rs).
`App` gives the form a full-screen pane, keyboard and mouse controls, Help,
commands and live reload. Your code owns the saved profile and decides whether
to accept a draft.

```rust
use myr::{
    App,
    form::{ModelForm, TextField},
};

#[derive(Clone)]
struct Profile {
    name: String,
    team: String,
}

struct Editor {
    saved: Profile,
    draft: ModelForm<Profile>,
}

fn validate(profile: &Profile) -> Result<(), String> {
    if profile.name.trim().is_empty() {
        return Err("A name is required".into());
    }
    Ok(())
}

fn editor() -> Result<App<Editor>, String> {
    let saved = Profile {
        name: "Ada".into(),
        team: "platform".into(),
    };
    let draft = ModelForm::new(
        &saved,
        [
            TextField::new("name", |p| &mut p.name),
            TextField::new("team", |p| &mut p.team),
        ],
    )?;

    Ok(App::new("hello-myr", Editor { saved, draft })
        .widget("profile", |app| &mut app.draft)
        .on_save(|app| app.draft.apply(&mut app.saved, validate))
        .status(|app| format!("Saved: {} · {}", app.saved.name, app.saved.team)))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    editor()?.run()
}
```

Run the editor from `hello-myr`. The override file can start out missing.

```sh
cargo run -- --config ui.myr
```

The **profile** pane opens with **name** focused. The footer shows
**Saved: Ada · platform**.

| Try | What happens |
| --- | --- |
| `j`, then `i` | Focus **team** and enter **INSERT** mode |
| `Ctrl-u`, then type `jupiter` | The team changes. The footer still says **platform** |
| `Esc`, then `:w` and `Enter` | The footer changes to **Saved: Ada · jupiter** |
| `?`, then `Esc` | Open Help for the current field, then close it |

While the app is running, save this line in `ui.myr` beside `Cargo.toml`.

```text
app { theme: 'paper' }
```

With color enabled, the background turns light and the focused border turns
purple. Ada's team stays **jupiter**. Press `q` to quit. This editor saves
in memory for one run.

[Your first Myr app](crates/myr/docs/getting-started.md) explains how the
draft, validation and live settings work.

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

Rust registers widgets and their settings. Myr places them in one row by default.
Use `.myr` to [change a pane's frame](crates/myr/docs/recipes/first-layout.md),
[load user settings](crates/myr/docs/recipes/configuration.md) or
[rearrange the screen](crates/myr/docs/layout.md) as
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
