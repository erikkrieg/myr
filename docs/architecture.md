# Workspace map

[Contributing](contributing.md) / Workspace architecture

[Home](../README.md) / Development

<details>
<summary>Table of contents</summary>

- [Where to change something](#where-to-change-something)
- [The language/runtime handoff](#the-languageruntime-handoff)
- [Editor distributions](#editor-distributions)

</details>

**One layout model, shared by the runtime and editor tools.** The LSP can understand
an app's configuration without running its TUI or linking its widgets.

```mermaid
flowchart TB
    accTitle: How the workspace crates fit together
    accDescr: Myr combines validated settings from source files and Rust declarations with an application model. The language server connects parsed source and an optional catalog to the editor.
    F[.myr source] --> L[myr-language: parse / format / source edits]
    L --> M[myr-layout: model / validate / merge]
    R[Rust declarations] --> M
    M --> T[myr: bind settings / arrange / render]
    L --> S[myr-lsp: editor protocol]
    S <--> N[Neovim or another LSP client]
    C[App catalog snapshot] -.-> S
    A[App models and services] <--> T
    classDef model fill:#203647,color:#d8f5ff,stroke:#81d4fa
    classDef runtime fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    classDef editor fill:#203b32,color:#d9f5e8,stroke:#8edbb3
    class M,L model
    class T,A runtime
    class S,N,C editor
```

*Arrows show data flow and use, not a complete Cargo dependency graph.*

## Where to change something

| Component | Scope |
| --- | --- |
| [`myr-layout`](../crates/myr-layout) | Defines app settings, screens, pane references, grids, conditions and JSON5 values. Tracks provenance and resolves layers. Widgets, terminal rendering, callbacks and I/O stay outside the model. |
| [`myr-language`](../crates/myr-language) | Handles parsing, source ranges, diagnostics, formatting, source edits and the config CLI. Reuses the resolver in `myr-layout`. The app persists its own data. |
| [`myr`](../crates/myr) | Binds widgets, decodes typed settings and manages geometry, focus and the terminal runtime. The host owns domain models and database queries. |
| [`myr-lsp`](../crates/myr-lsp) | Implements the standard editor protocol using `myr-language`. Runs without the terminal framework or the app. |
| [`myr-macros`](../crates/myr-macros) | Derives `Widget` by delegating to a field. The generated code uses Myr's widget runtime. |
| [`myr-period`](../crates/myr-period) | Provides pure calendar and period expressions. Report queries and account data stay in the app. |
| [`editors/neovim`](../editors/neovim) | Provides the Neovim runtime and embeddable syntax assets. The LSP executable ships separately. |

## The language/runtime handoff

1. **Parse:** `myr-language::Document` retains source text and ranges.
2. **Resolve:** its overrides use the same `myr-layout` types that Rust callers construct.
3. **Bind:** `myr` decodes the resolved settings using the registered app and widget contracts.
4. **Publish:** the host applies the complete configuration only after every binding succeeds.

> [!IMPORTANT]
> Layer order and layout replacement are implemented once, in `myr-layout`.
> A failed app or widget decode rejects the complete runtime configuration. Keep the last
> good configuration active; never apply half a candidate.

`PaneCatalog::model` exposes the renderer-independent catalog. A tooling catalog
adds explicit setting descriptions, types, and choices to that model. It is a
versioned data snapshot, with no callbacks. Undescribed JSON5 keys remain open.

`app { ... }` has its own defaults → user precedence. Myr owns `startScreen`,
`theme`, `themes`, `style`, `background`, `backgroundImage`, `navigationKeys`,
`graphics` and `floatingOverlay`. The runtime
exposes custom values through a `SettingsContract`. The host chooses
when to apply custom settings and consumes the initial screen only at startup.
Neither the resolver nor the watcher navigates or owns application data.

Theme palettes and inline definitions are validated in `myr-layout` without I/O.
`myr-language::themes` loads explicitly referenced JSON5 palette files; runtime
binding and catalog validation use that same loader. The watcher observes the user
config, shared preferences, selected theme file and configured background image.
`myr::theme::Theme` maps semantic colors to
Ratatui styles, and `ConfigSession` owns the active selection, preview and persistence.
The terminal runner uses `Application::configuration` to route framework pane input
and read the session's [graphics preference](../crates/myr/docs/ui-styling.md#optional-kitty-graphics).
The widget supplies its text and optional image. The runner owns terminal image
uploads and placements.
Hosts provide their normal configuration source, draw framework content through
`ConfigSession::draw_pane` in ordinary pane order, include session actions in
help/commands, and forward otherwise unhandled actions.
The session publishes complete saved configurations so hosts can also apply custom
settings changed concurrently. Domain models remain outside this session.

Screen membership is the union of grid variants and the screen's optional
`floating` list. The shared model validates that the two are disjoint. The runtime
binds names to existing targets; `PaneHost` coordinates one active float and its
focus while the app retains its widgets. Config reload never constructs another
model or router visit. See [floating membership](../crates/myr/docs/layout.md#optional-floating-panes).

The CLI and LSP both use `myr-language::diagnostics::warnings` for advisory name
checks. Clients format locations and severity; they do not reinterpret or merge
case-sensitive identities.

Layout geometry is a flat grid of equal cells. Repeated pane names form
rectangular spans; terminal-size conditions select a complete alternative grid.
Rust declarations and `.myr` source share this model. Conditions always inspect
the full terminal dimensions, even when screen chrome reduces the content area.
There are no configurable tracks, gaps, or nested groups. JSON5 settings remain
available for app and widget behavior. See [grids](../crates/myr/docs/layout.md#grids).

The unpublished [`myr-checks` tool](../tools/checks) drives compiled
examples and builds independent guide consumers. Applications have no
dependency on its terminal emulator, fixtures or capture utilities.
See [validation](testing.md) for focused commands.

## Editor distributions

The standalone Neovim plugin exports only runtime files from `editors/neovim`.
The LSP is a separate executable. Users do not need to install the terminal
framework to use either one.

The small `myr-neovim` asset crate lets config-enabled apps embed highlighting for
an editor session without referencing files outside their Cargo package.

**Next:** [Runtime concepts](../crates/myr/docs/architecture.md) ·
[Catalogs](catalogs.md) · [Distributions](distributions.md)
