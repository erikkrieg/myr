# Myr framework

Build terminal apps from widgets inside configurable panes. Hosts own data, routes,
and persistence; Myr owns presentation, focus, input and terminal lifecycle.

Start with the [small starter](docs/getting-started.md), then choose a focused path:

| Task | Guide or executable example |
| --- | --- |
| Render a custom widget in a `.myr` layout | [Starter](examples/starter/main.rs) |
| Configure panes and apply user overrides | [Layout guide](docs/layout.md) · [layout example](examples/layout/main.rs) |
| Forms, tables and typed navigation | [Framework guide](docs/guide.md) · [playground](examples/playground/main.rs) |
| Background loads, cancellation and saves | [background example](examples/background/main.rs) |
| Understand ownership and lifecycle | [Architecture](docs/architecture.md) |
| Style components consistently | [UI styling](docs/ui-styling.md) |

Run `cargo doc --locked -p myr --all-features --open` inside the pinned development
shell for public API documentation. `just` lists development commands. See the
[validation guide](../../docs/testing.md) for focused checks.

Optional Cargo features are `layout-config`, `derive`, `json5`, and `period-picker`.
They are off by default. Apps choose their own widget settings; using a table
internally does not expose its columns or settings automatically.
