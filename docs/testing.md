# Validation

[Contributing](contributing.md) / Validation

Use the [pinned shell](development-loop.md) from the repository root.
Run one Cargo command at a time and reuse the same target directory.
Use synthetic data in all fixtures. For broad validation, run `just check`.

## Run the headless terminal gate

```sh
bash tools/ci.sh terminal
```

This builds the examples and tools together. It checks the palette reference,
Neovim syntax and LSP integration, the guide apps, and the terminal workflows.
The [Rust driver](../tools/checks/src/terminal.rs) starts each program in a
pseudo-terminal with a disposable home and working directory. It reads the
rendered screen, sends input, and checks terminal restoration. Timeouts
include the expected state and the last screen.

## Repeat a focused check

Use `just test-ui` for all terminal cases or name the affected cases.
For instance, after changing live layout updates, run the following command.

```sh
just test-ui layout editors
```

| Case | Behavior |
| --- | --- |
| `driver` | Detect a failed child, unrestored terminal state and interrupted drawing |
| `docs` | Showcase, playground, help and starter views |
| `text` | Search the showcase response, jump between matches and clear highlights in color and monochrome |
| `layout` | Screen history, compact spans, floating panes, resizing and invalid reloads |
| `editors` | Retained drafts, Neovim highlighting and simulated Rex and Zellij sessions |
| `themes` | Built-in colors, monochrome output, preview, persistence and palette recovery |
| `playground` | Selection, sorting, command completion, history, forms, dates and large tables |
| `pointer` | Mouse reporting, drag capture and resize |
| `flow` | Expansion, navigation, selection and clipboard output |
| `kitty` | Graphics protocol and fallback |
| `background` | Slow requests, retries, saves and log views |
| `shared-data` | Shared consumers and work that outlives a view |
| `directory` | Directory navigation and filtering |
| `neovim` | Syntax highlighting in a real editor terminal |

Use unit tests for parser and command logic, a buffer for widget output, and
a test backend for composition. Use the terminal for behavior that depends
on the running application.

| Task | Command |
| --- | --- |
| Check the language server over stdio and in Neovim | `just test-lsp` |
| Check Neovim syntax and terminal colors | `just test-syntax` |
| Check Markdown links and compile standalone Rust blocks | `just check-docs` |
| Check default, minimal, optional and external consumers | `just check-features` |
| Run the starter, directory, showcase and layout example tests | `just test-examples` |

## Inspect captures separately

```sh
out=$(mktemp -d) && just capture "$out" flow layout
```

Choose a new or empty directory outside the checkout. Compare each
screenshot with its decoded text and inspect the layout at reading size.
Without case names, `just capture` takes the four
[documentation images](assets/README.md). The regular suites write no
screenshots. Keep temporary files out of Git.
