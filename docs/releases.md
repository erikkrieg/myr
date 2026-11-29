# Compatibility and releases

[Contributing](contributing.md) / Release policy

Myr is private and experimental. `0.1.0` is the current development line, not a
promise that every commit on main is interchangeable. The guides follow `main`;
Cargo records each application's resolved dependency in `Cargo.lock`. Release artifacts
record their reviewed source revision. Breaking Rust API or `.myr` grammar
changes require an upgrade note and a minor version bump before the next tagged
release. Patch releases preserve public behavior and accepted configuration.
Persisted recovery and catalog formats carry independent versions; unknown
versions are rejected without deleting drafts or guessing their meaning.

Use server, plugin and application catalog exports from the same release/source
revision when possible. The plugin speaks standard LSP, but available settings and
language features depend on the server and the host's catalog. Re-export the catalog
after changing app defaults or declared settings. The plugin contains no server
binary, application state or Rust sources. No public registry/Mason distribution
or license change is implied.

Rust minimum: 1.90 (pinned in the workspace). Neovim minimum for the LSP setup and
health module: 0.11. Nix definitions cover ARM/Intel macOS and Linux; this quality
pass is verified on ARM macOS only. Other targets need a native smoke check before
a release claims support. Windows terminal/editor integration is not qualified.
Suspend remains the editor fallback when a supported multiplexer is unavailable.

## Manual release (CI is intentionally out of scope)

1. Review the changelog, API/language changes, catalog/recovery versions and upgrade
   notes. Commit a clean source tree; record the exact revision and chosen targets.
2. Run focused checks for changes, then the appropriate integration/package checks.
   Keep Cargo/Nix runs serial and bounded as in `development-loop.md`. Build the
   standalone tools with `MYR_BUILD_REVISION=COMMIT cargo build --locked --release
   -p myr-lsp -p myr-language --bins`, or use the pinned Nix packages. Nix records its
   source revision (and explicitly marks dirty inputs).
3. Verify `myr-lsp --version`, `myr-config --version`, and an actual Neovim session.
   Unstamped local builds report `development`; they are not release artifacts.
4. Export the tools with `python3 -B tools/distribute.py tools DEST --revision COMMIT
   --server target/release/myr-lsp --config target/release/myr-config
   --target aarch64-apple-darwin --archive`. Export the plugin using the same revision
   and `neovim DEST --revision COMMIT --archive`. Use Python 3.11 or newer.
5. Check the manifest hashes, target and versions; install the exported runtime
   without the monorepo on Neovim's runtime path. Smoke-test those binaries and
   plugin. Archives have stable ordering, ownership and timestamps. Binary builds
   are not claimed bit-reproducible across different compilers/platforms.
6. Tag the reviewed commit and publish the private artifacts/plugin with source
   metadata and checksums. Record validation and verified platforms. Do not publish
   untested target binaries or user configuration. Update application pins only
   after its focused integration checks pass.

The exporter verifies tool-reported revision/version and records hashes; this is
traceability, not a signed supply-chain attestation. It does not cross-compile.
The declared target must match the machine that built and tested the executable.

## Upgrading this development line

Existing pane/screen overrides remain accepted except for the newly reserved
name `app` described below. A current application catalog is optional;
without it the LSP offers syntax/document services and the CLI labels checks as
syntax-only. Formatting is explicit. Durable drafts are opt-in for other apps;
The layout playground enables them. Before upgrading with an editor
open, close it and synchronize or retain the draft; do not delete the recovery
metadata to clear a conflict.

### Grid sizing

`GridSpec` now has named `cells` and `sizing` fields. Prefer `GridSpec::rows`
with `with_columns`, `with_rows` and `with_gaps` builders; direct tuple
construction and `.0` access must migrate to the named fields. Geometry methods
now return `ArrangeError`: `Grid` reports fixed-track/gap overflow and `Pane`
wraps the existing `TooSmall` minimum-size error.

Re-export application catalogs with the updated app and use matching language
tools: catalog version 2 introduced the new grid representation. Existing `.myr`
grids keep their equal sizing and zero gaps. These Rust API changes require a
minor version bump before the next tagged release.

### Application settings

| Surface | Migration |
| --- | --- |
| Rust `ApplicationDefinition` | Prefer `new(panes, screens)`; struct literals need `settings` |
| Rust `Overrides` | Add `app: None` or use `..Default::default()` |
| Typed settings | `SettingsContract` / `ResolvedSettings` are shared by apps and widgets; old widget names remain aliases |
| Scoped editors | Handle the new `EditScope::Application` variant and `editAppConfig` command |
| `.myr` names | `app` is now reserved, case-insensitively, for the unnamed application block |
| Tooling catalog | Version **3** carries app defaults and `app_settings`; re-export with matching tools |

Use `with_app_settings` to register app defaults and a custom decoder. Embedded
values override contract defaults; user values override both. `startScreen` is
validated by Myr and excluded from custom decoding. Consume it only at startup;
configuration reload must preserve the current route and history. These Rust and
reserved-name changes require a minor version bump before the next tagged release.

## Screen floating panes

`ScreenPatch` gains `floating`; struct literals should use `..Default::default()`
or supply the field. `ScreenSpec::with_floating(&["notes"])` declares optional
panes outside the grid. Runtime `Layout::panes()` now includes these targets;
use `PaneHost::arrange` for visible fixed targets.

Catalog version **4** records this presentation. Re-export catalogs and update
the LSP/config CLI together; older tools cannot interpret the new membership.
Existing `.myr` files keep their behavior. Screens without `floating` inherit an
empty list unless the application supplies one.

## Advisory name diagnostics

`myr_language::diagnostics::warnings(document, catalog)` combines parser warnings
with case-mismatch analysis. `Document::warnings` remains the parser-only list.
`Warning` now includes `related: Vec<Source>`; callers constructing warnings must
supply it. The catalog format and case-sensitive layout identity are unchanged.

## Rust grid groups

The shared model and runtime support [layout-only groups](../crates/myr/docs/recipes/grid-groups.md).
Existing flat builders and geometry keep their behavior.

| Surface | Migration |
| --- | --- |
| `GridSpec` struct literals | Add `groups: vec![]`; `GridSpec::rows` needs no change |
| Construct a child grid | Attach `GroupSpec::new(name, layout)` with `with_group` |
| Shared validated `Grid` traversal | Use `nodes()` for ordered pane/group nodes; `regions()` still returns direct pane regions only |
| Leaf membership | `Layout::panes()` traverses descendants and variants; runtime membership also includes optional floats |
| `ArrangeError` exhaustive matches | Handle `Group { path, source, area, cause }` |
| Nested hosts with screen chrome | Pass the same content rectangle to `availability_in`, `pane_chooser_in`, and `PaneHost::open_in` as to `arrange` |
| Catalog export | Version **5** preserves the complete tree; current tools also accept flat version 4 |
| Scoped source editing | Screen/file buffers serialize nested groups; unchanged geometry stays inherited |

Group names cannot shadow catalog panes. Sibling groups reserve all their possible
leaves, so sharing a pane across sibling variants is rejected even if the app
considers their conditions mutually exclusive. Reuse is allowed within alternatives
of one layout. The existing settings cascade and whole-layout replacement rules
are unchanged. These Rust API changes require a minor version bump before the next
tagged release.

## Nested groups in `.myr`

[Grid-local declarations](../crates/myr/docs/layout.md#nest-independent-grids) map
to the existing `GroupSpec` model. Update the CLI, LSP and Neovim runtime together
to edit this syntax. Existing flat files need no migration: `group` remains legal
as a pane name or ordinary cell. Catalog version **5** is unchanged.

| Surface | New behavior |
| --- | --- |
| Parser and formatter | Recursive grids, child sizing and variants, retained comments and source locations |
| Scoped editing | Active nested screen/file buffers; only changed geometry becomes a full layout override |
| LSP | Local group completion, nested symbols, hover, definitions and same-file references |
| Neovim | Recursive grid highlighting, contextual group declarations and embedded JSON5 |

Group definitions follow their containing grid's rows. Group names are local to
that grid and cannot shadow catalog panes. No group-level settings cascade or
cross-grid references are introduced. Invalid saves and external-file conflicts
retain the last good user file.
