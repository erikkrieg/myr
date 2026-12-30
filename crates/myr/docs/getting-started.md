# Your first Myr app

[Documentation](guide.md) / Getting started

<details>
<summary>Table of contents</summary>

- [Before you start](#before-you-start)
- [1. Create your application](#1-create-your-application)
- [2. Bind the fields](#2-bind-the-fields)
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

`layout-config` enables the `App` builder and live `.myr` settings.

## 2. Bind the fields

Replace `src/main.rs` with this program. Start with the two `TextField` lines.
They name the fields and tell Myr where to find each string in a profile.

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

`saved` holds the profile your app has accepted. `ModelForm` starts a draft
from those values. The draft stays separate while you type. Registering it
as `profile` puts it on the default `home` screen. Myr builds the frame, routes
input and fills the available space with that one pane.

## 3. Run the profile editor

From `hello-myr`, run the app with a path for your first override.

```sh
cargo run -- --config ui.myr
```

Cargo records the Myr revision in `Cargo.lock`. The file `ui.myr` can be
missing. Look for **profile** on the border and **NORMAL** and
**Saved: Ada · platform** in the footer. The **name** field has focus.
Use a terminal at least 60 columns wide and 14 rows high to see the example
as pictured. Press `?` for Help and `Esc` to close it.

## 4. Edit and apply a draft

1. Press `j` to move down to **team**. Press `i` to enter **INSERT** mode.
2. Press `Ctrl-u` to clear the team, then type `jupiter`. This time the `j`
   goes into the field. The footer still says **platform**.
3. Press `Esc` to leave Insert mode. The draft stays in place.
4. Type `:w` and press `Enter`. The footer now reads **Saved: Ada · jupiter**.
5. Press `k` to return to **name**. Press `i`, `Ctrl-u`, then `Esc`. Type
   `:wq` and press `Enter`. Look for **A name is required**. The editor
   stays open. Press `i`, type `Ada`, press `Esc` and then `a` to apply.

`a`, the **apply** button, `:w` and `:wq` use the same save handler.
`apply` builds a candidate profile and calls `validate`. Only success
replaces `saved` and clears the draft's change marks. You could write the
candidate to a file in that callback. Here the values live in memory for
one run.

## 5. Try the Paper theme

Leave the editor running in Normal mode. In a second window, create
`ui.myr` beside `Cargo.toml` and save this line.

```text
app { theme: 'paper' }
```

With color enabled, the background turns light and the focused border turns
purple. Ada's team stays **jupiter**. To see a change in monochrome, add
`pane profile { title: 'contact card' }` on a new line. The pane title changes
as soon as Myr reloads the file.

Clear the file and save to restore the defaults. Press `q` in Normal mode
to quit. Run `cargo run -- --no-config` to start with built-in defaults only.

## Build on it

| Add… | Read |
| --- | --- |
| A table beside an editable form | [Team directory with live settings](tutorials/directory.md) |
| Another color scheme | [Choose or create a theme](recipes/themes.md) |
| More pane settings and layout rules | [Customize the starter pane](recipes/first-layout.md) |
| A selectable, sortable table | [Tables](reference/tables.md) |
| Another screen and a record details route | [Navigation](concepts/navigation.md) |
| More field types and form actions | [Forms](reference/interaction.md#forms) |
| A save operation that takes time | [Background work](concepts/background-work.md) |
| Configuration in a custom host | [Configuration integration](recipes/configuration.md) |

Compare your app with the [starter source](../examples/starter/main.rs) or
[explore the demos](playground.md). To work on Myr itself, start with
[Contributing](../../../CONTRIBUTING.md).
