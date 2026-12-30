# Myr documentation

[Build a profile editor](getting-started.md) in a new Rust app. Then
[add a table beside the form](tutorials/directory.md) and try live settings.
To explore first, [run a packaged demo](playground.md) without a checkout.

## Choose an application interface

| What your app needs | Start with | Example |
| --- | --- | --- |
| A screen with standard controls and live configuration | [`App`](getting-started.md) with `layout-config` | [Profile](../examples/starter/main.rs) · [Directory](../examples/directory/directory.rs) |
| A small display or custom keyboard loop | `terminal::Program` | [Draw a greeting](../src/lib.rs) |
| Routes, custom drawing or event hooks | [`ConfiguredApplication`](recipes/input-routing.md#route-a-configured-screen) with `layout-config` | [Configuration lifecycle](recipes/configuration.md#coordinate-the-config-lifecycle) |
| Raw terminal events or a custom input protocol | [`Application`](reference/public-api.md#input-ownership) | [Input dispatcher](recipes/input-routing.md#dispatch-to-the-retained-widget) |

Start with `App::run` to use the defaults. For a custom host, [register the screen setup](recipes/configuration.md#coordinate-the-config-lifecycle)
and call `terminal::run`. Myr supplies the `Application` implementation.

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
| Display and sort records | [Tables](reference/tables.md) · [playground](../examples/playground/main.rs) |
| Filter the same data in two panes | [Shared table models](reference/tables.md#share-a-model-between-views) · [Pointer input and copying](recipes/pointer-tables.md) |
| Explore incoming and outgoing hierarchies | [Flow diagrams](reference/flow.md) · [flow](../examples/flow.rs) |
| Show images with a text fallback | [Optional Kitty graphics](ui-styling.md#optional-kitty-graphics) · [color swatches](../examples/kitty.rs) |
| Edit several selected records | [Batch editing](recipes/batch-editing.md) · `Form::changes` + `FormSession` |
| Map keys to actions and Help | [Input routing](recipes/input-routing.md) · [Action catalog](reference/interaction.md#describe-actions-once) |
| Add keyboard, mouse, or form input | [Interaction](reference/interaction.md) · [playground](../examples/playground/main.rs) |
| Add help, commands, logs, or history | [Utility panes](reference/utility-panes.md) · [layout](../examples/layout/main.rs) |
| Keep a preview up to date | [LatestWorker](concepts/background-work.md#load-only-the-latest-selection) · [WakeHandle](concepts/background-work.md#wake-the-ui-from-your-own-worker) |
| Load and save without blocking | [Background work](concepts/background-work.md) · [background](../examples/background/main.rs) |
| Inspect focus, pane sizes and available shortcuts | [Live inspector](reference/interaction.md#inspect-a-running-screen) · `MYR_INSPECT=1` |
| Measure input latency and slow frames | [Performance diagnostics](recipes/performance.md) · `MYR_PERF` and `perf::Observer` |
| Share data across panes and screens | [Shared queries](concepts/background-work.md#share-a-query-between-views) · [shared-data](../examples/shared-data/main.rs) |
| Open an external editor | [Editor hosts](recipes/external-editors.md) · [layout](../examples/layout/main.rs) |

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
| Validate or format a file in Neovim | [Editor tools](../../../docs/neovim.md) · [LSP capabilities](../../../docs/lsp.md) |
| Provide app-aware completion and validation | [Application catalogs](../../../docs/catalogs.md) |
| Recover a config draft after a crash | [Durable drafts](../../../docs/config-recovery.md) |

## API reference

See [public API contracts](reference/public-api.md) for features, input ownership
and [compatibility](../../../docs/releases.md). For drawing and colors,
see [visual style](ui-styling.md). Generate Rustdoc for the version your app
uses from its directory.

```sh
cargo doc -p myr --open
```

## Contribute to Myr

[Set up a checkout](../../../docs/contributing.md) to change Myr or its examples
and run the project checks.
