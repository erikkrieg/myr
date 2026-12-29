# Myr documentation

**Build your own terminal application.** Start with a complete Rust app, then
choose the concepts and interactions you need.

| I want to… | Start with |
| --- | --- |
| Build an app using Myr | [Your first Myr app](getting-started.md) — add the dependency, write the app, and run it |
| Connect a table to a details pane | [Build a directory](tutorials/directory.md) with filtering, drafts and live configuration |
| Understand the design before coding | [Understand Myr](architecture.md) — widgets, panes, screens, and data ownership |
| Try the available interactions | [Explore the playground](playground.md) — selection, navigation, forms, and loading |

## Choose an application interface

| For this app | Implement | Start with |
| --- | --- | --- |
| Small keyboard app or display | [`Program`](getting-started.md) | `draw`, then `mode` and `update` as needed |
| Panes, focus, commands and Help | [`ConfiguredApplication`](tutorials/directory.md) with `layout-config` | Choose `Message` and implement `session`, `controls`, `render` and `message` |
| Raw events or a custom input protocol | [`Application`](reference/public-api.md#input-ownership) | Input ownership and redraw rules |

Myr already implements `Application` for configured apps. Add
[`Reloadable`](recipes/configuration.md#reload-a-configured-application) and call
`terminal::run_configured` for automatic widget setup and live configuration.

## Learn the concepts

| Question | Read |
| --- | --- |
| What's a screen, pane, or widget? Where does data live? | [Understand Myr](architecture.md) |
| How do custom widgets and settings fit together? | [Widgets and panes](concepts/widgets-and-panes.md) |
| How are parent links different from history? | [Navigation](concepts/navigation.md) |
| Who loads data and handles stale results? | [Background work](concepts/background-work.md) |
| What belongs to the language versus the runtime? | [Workspace architecture](../../../docs/architecture.md) |

## Build an interaction

| Task | Guide · Example source |
| --- | --- |
| Build a modal form with a `.myr` layout | [First app](getting-started.md) · [starter](../examples/starter/main.rs) |
| Display and sort records | [Tables](reference/tables.md) · [playground](../examples/playground/main.rs) |
| Explore incoming and outgoing hierarchies | [Flow diagrams](reference/flow.md) · [flow](../examples/flow.rs) |
| Show images with a text fallback | [Optional Kitty graphics](ui-styling.md#optional-kitty-graphics) · [color swatches](../examples/kitty.rs) |
| Edit several selected records | [Batch editing](recipes/batch-editing.md) · `Form::changes` + `FormSession` |
| Add keyboard, mouse, or form input | [Interaction](reference/interaction.md) · [playground](../examples/playground/main.rs) |
| Add help, commands, logs, or history | [Utility panes](reference/utility-panes.md) · [layout](../examples/layout/main.rs) |
| Load and save without blocking | [Background work](concepts/background-work.md) · [background](../examples/background/main.rs) |
| Measure input latency and slow frames | [Performance diagnostics](recipes/performance.md) · `MYR_PERF` and `perf::Observer` |
| Share data across panes and screens | [Shared queries](concepts/background-work.md#share-a-query-between-views) · [shared-data](../examples/shared-data/main.rs) |
| Open an external editor | [Editor hosts](recipes/external-editors.md) · [layout](../examples/layout/main.rs) |

[Route pointer input and copy selections](recipes/pointer-tables.md) shows how two tables share a screen while keeping independent focus, marks and filters.

## Configure an app

| Task | Read |
| --- | --- |
| Choose a palette or share a custom theme | [Themes](recipes/themes.md) |
| Compare theme colors and their UI roles | [Visual palette reference](reference/palettes.md) |
| Customize an embedded `.myr` file | [Pane configuration](recipes/first-layout.md) |
| Understand grids, settings, and override priority | [The `.myr` language](layout.md) |
| Register panes and apply user edits live | [Configuration integration](recipes/configuration.md) |
| Reach panes hidden by a narrow layout | [Temporary pane access](recipes/omitted-panes.md) |
| Edit one pane, one screen, or the whole config | [Scoped editing](recipes/editing-config.md) |
| Validate or format a file; connect Neovim | [Editor tools](../../../docs/neovim.md) · [LSP capabilities](../../../docs/lsp.md) |
| Provide app-aware completion and validation | [Application catalogs](../../../docs/catalogs.md) |
| Recover a config draft after a crash | [Durable drafts](../../../docs/config-recovery.md) |

## API reference

See [Public API contracts](reference/public-api.md) for features, input ownership and compatibility.

From your application's directory, generate the API reference for its Myr dependency:

```sh
cargo doc -p myr --open
```

[Visual style](ui-styling.md) · [Compatibility](../../../docs/releases.md)

## Contribute to Myr

Use the [contributor guide](../../../docs/contributing.md) for source setup,
workspace commands, example development, and tests. The source links above are
implementation references; [packaged demos](playground.md) can be run without a checkout.

> [!NOTE]
> Guides explain how the pieces work together. Rustdoc documents individual types
> and methods; the runnable examples show complete event loops.
