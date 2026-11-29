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

| Package / directory | Owns | Does not own |
| --- | --- | --- |
| [`myr-layout`](../crates/myr-layout) | Application settings, screens, pane references, grids, conditions, JSON5 values, provenance, layer resolution | Widgets, terminal rendering, callbacks, I/O |
| [`myr-language`](../crates/myr-language) | Parsing, source ranges, diagnostics, formatting, source edits, config CLI | App persistence or a second layout resolver |
| [`myr`](../crates/myr) | Widget binding, typed settings, geometry, focus, terminal runtime | Domain models or database queries |
| [`myr-lsp`](../crates/myr-lsp) | Standard editor protocol backed by the language crate | Terminal framework or app execution |
| [`myr-macros`](../crates/myr-macros) | `Widget` delegation derive | A separate widget runtime |
| [`myr-period`](../crates/myr-period) | Pure calendar and period expressions | Report queries or account data |
| [`editors/neovim`](../editors/neovim) | Neovim runtime and embeddable syntax assets | The LSP executable |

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

`app { ... }` has its own defaults → user precedence. Myr owns `startScreen`;
the runtime exposes custom values through a `SettingsContract`. The host chooses
when to apply custom settings and consumes the initial screen only at startup.
Neither the resolver nor the watcher navigates or owns application data.

Screen membership is the union of grid variants and the screen's optional
`floating` list. The shared model validates that the two are disjoint. The runtime
binds names to existing targets; `PaneHost` coordinates one active float and its
focus while the app retains its widgets. Config reload never constructs another
model or router visit. See [floating membership](../crates/myr/docs/layout.md#optional-floating-panes).

The CLI and LSP both use `myr-language::diagnostics::warnings` for advisory name
checks. Clients format locations and severity; they do not reinterpret or merge
case-sensitive identities.

Rust and `.myr` layouts can contain explicit, layout-only groups. `myr-layout` validates the
whole tree and its union of leaf membership; `myr` recursively allocates rectangles
with the existing track rules. Only leaf panes bind to widgets and focus targets.
Root variants use terminal size; child variants use their allocated rectangle.

The parser maps grid-local `group` declarations directly to `GroupSpec`. The
formatter, scoped editor and LSP traverse that same tree; group references resolve
only within their containing grid. Catalog version 5 carries the complete tree.
See [group syntax](../crates/myr/docs/layout.md#nest-independent-grids),
[Rust integration](../crates/myr/docs/recipes/grid-groups.md) and the
[composition evidence](design/layout-composition.md).

## Editor distributions

The standalone Neovim plugin exports only runtime files from `editors/neovim`.
The LSP is a separate executable. Users do not need to install the terminal
framework to use either one.

The small `myr-neovim` asset crate lets config-enabled apps embed highlighting for
an editor session without referencing files outside their Cargo package.

**Next:** [Runtime concepts](../crates/myr/docs/architecture.md) ·
[Catalogs](catalogs.md) · [Distributions](distributions.md)
