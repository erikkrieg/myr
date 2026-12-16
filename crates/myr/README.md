# Myr framework

**Modal interaction. Highly configurable panes and screens.**

[Start](docs/getting-started.md) · [Understand](docs/architecture.md) ·
[Guides](docs/guide.md) · [Playground](docs/playground.md) · [Visual style](docs/ui-styling.md)

![A screen contains panes; panes frame widgets; the app owns shared data.](../../docs/assets/screen-anatomy.svg)

Myr builds on Ratatui with Vim-style interaction modes, reusable widgets, typed
routes, and layouts and settings that users can customize through `.myr` files.
Your application owns models, background work, validation, and persistence.

## Start small

Create your own Rust application with the [complete quickstart](../../README.md#quickstart).
The [first-app tutorial](docs/getting-started.md) covers dependency setup, a complete
program, and running it. Myr uses an experimental API. Keep the resolved Git revision in your lockfile.
Use the [guide index](docs/guide.md) when you need a particular interaction.

## Optional features

All features below are off by default.

| Feature | Adds |
| --- | --- |
| `layout-config` | `.myr` file parsing, live configuration, scoped editing |
| `derive` | Delegating `#[derive(Widget)]` for custom wrapper widgets |
| `json5` | JSON5 syntax highlighting inside your TUI |
| `period-picker` | A date-expression field and preset selector |

From your application, run `cargo doc -p myr --open` for its dependency API.
To work on Myr itself, see [contributing](../../docs/contributing.md).
