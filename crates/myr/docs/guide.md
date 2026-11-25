# Myr documentation

**Choose a starting point.** You can begin with a working app or with the concepts
behind it.

| I want to… | Start with |
| --- | --- |
| Make a small change and see it work | [Your first Myr app](getting-started.md) — change a pane title and widget content |
| Understand the design before coding | [Understand Myr](architecture.md) — widgets, panes, screens, and data ownership |
| Try the available interactions | [Explore the playground](playground.md) — selection, navigation, forms, and loading |

## Learn the concepts

| Question | Read |
| --- | --- |
| What's a screen, pane, or widget? Where does data live? | [Understand Myr](architecture.md) |
| How do custom widgets and settings fit together? | [Widgets and panes](concepts/widgets-and-panes.md) |
| How are parent links different from history? | [Navigation](concepts/navigation.md) |
| Who loads data and handles stale results? | [Background work](concepts/background-work.md) |
| What belongs to the language versus the runtime? | [Workspace architecture](../../../docs/architecture.md) |

## Build an interaction

| Task | Guide | Runnable example |
| --- | --- | --- |
| Render a custom widget | [First app](getting-started.md) | [starter](../examples/starter/main.rs) |
| Display and sort records | [Tables](reference/tables.md) | [playground](../examples/playground/main.rs) |
| Add keyboard, mouse, or form input | [Interaction](reference/interaction.md) | [playground](../examples/playground/main.rs) |
| Add help, commands, logs, or history | [Utility panes](reference/utility-panes.md) | [layout](../examples/layout/main.rs) |
| Load and save without blocking | [Background work](concepts/background-work.md) | [background](../examples/background/main.rs) |
| Open an external editor | [Editor hosts](recipes/external-editors.md) | [layout](../examples/layout/main.rs) |

## Configure an app

| Task | Read |
| --- | --- |
| Understand grids, settings, and override priority | [The `.myr` language](layout.md) |
| Register panes and apply user edits live | [Configuration integration](recipes/configuration.md) |
| Edit one pane, one screen, or the whole config | [Scoped editing](recipes/editing-config.md) |
| Validate or format a file; connect Neovim | [Editor tools](../../../docs/neovim.md) · [LSP capabilities](../../../docs/lsp.md) |
| Provide app-aware completion and validation | [Application catalogs](../../../docs/catalogs.md) |
| Recover a config draft after a crash | [Durable drafts](../../../docs/config-recovery.md) |

## Reference and development

[Visual style](ui-styling.md) · [Crate map](../../../docs/architecture.md) ·
[Focused checks](../../../docs/testing.md) · [Releases](../../../docs/releases.md)

Generate the Rust API reference locally from the repository's development shell:

```sh
cargo doc --locked -p myr --all-features --open
```

> [!NOTE]
> Guides explain how the pieces work together. Rustdoc documents individual types
> and methods; the runnable examples show complete event loops.
