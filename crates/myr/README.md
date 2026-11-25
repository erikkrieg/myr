# Myr framework

**Widgets inside configurable panes. Screens with meaningful navigation.**

[Start](docs/getting-started.md) · [Understand](docs/architecture.md) ·
[Guides](docs/guide.md) · [Playground](docs/playground.md) · [Visual style](docs/ui-styling.md)

![A screen contains panes; panes frame widgets; the app owns shared data.](../../docs/assets/screen-anatomy.svg)

Myr builds on Ratatui with reusable interaction components, typed routes,
configuration, and terminal lifecycle management. Your application owns models,
background work, validation, and persistence.

## Start small

```sh
# From the repository root, inside nix develop:
cargo run --locked -p myr --features layout-config --example starter
```

The [starter walkthrough](docs/getting-started.md) connects the code to what you see.
Use the [guide index](docs/guide.md) when you need a particular interaction.

## Optional features

All features below are off by default.

| Feature | Adds |
| --- | --- |
| `layout-config` | `.myr` file parsing, live configuration, scoped editing |
| `derive` | Delegating `#[derive(Widget)]` for custom wrapper widgets |
| `json5` | JSON5 syntax highlighting inside your TUI |
| `period-picker` | A date-expression field and preset selector |

For API documentation, run `cargo doc --locked -p myr --all-features --open`.
For contributor checks, see [testing](../../docs/testing.md).
