# Contributing to Myr

[Home](../README.md) / Contributors

**This guide is for working on Myr itself.** To use the library in your own Rust
application, start with [Your first Myr app](../crates/myr/docs/getting-started.md).

Read [how to prepare a change for main](commits.md) for pull request titles,
local hooks, review and release signing.

<details>
<summary>Table of contents</summary>

- [Set up the checkout](#set-up-the-checkout)
- [Run and change examples](#run-and-change-examples)
- [Choose focused checks](#choose-focused-checks)
- [Work on language and editor tools](#work-on-language-and-editor-tools)
- [Review documentation](#review-documentation)
- [Maintain distributions](#maintain-distributions)
- [Contributions and licensing](#contributions-and-licensing)

</details>

## Set up the checkout

You need GitHub access to this private repository and Nix with flakes enabled:

```sh
git clone git@github.com:erikkrieg/myr.git
cd myr
nix develop
```

Run the commands on this page from the repository root in that shell. The default
shell supplies the pinned Rust toolchain, `just`, Neovim, and Python test dependencies.
It uses checkout-local Cargo caches and targets. Keep one shell open and run Cargo
commands serially; see the [development loop](development-loop.md).

The `app` shell is for consumers and contains only Rust and Git. It does not
replace this contributor environment.

[Workspace architecture](architecture.md) maps the runtime, layout model, parser,
LSP, and editor assets. Read the applicable `AGENTS.md` before making changes.

## Run and change examples

| Command | Exercise |
| --- | --- |
| `just ui-showcase` | API workbench with tables, JSON, chart, form, and diagnostics |
| `just ui-playground` | Selection, navigation, forms, commands, and periods |
| `just ui-background` | Slow loads, saves, failure, and stale worker results |
| `just ui-shared-data` | Shared app queries, independent views, and saves after navigation |
| `just ui-layout` | Embedded defaults, user overrides, and config editing |

Arguments pass through where supported, for example:

```sh
just ui-playground --rows 10000
just ui-layout --user-config crates/myr/examples/layout/user.myr
```

The layout demo otherwise reads `myr-demo.myr` from the working directory. Choose
an explicit scratch path when experimenting, and do not commit personal settings.
Its `app.myr` is embedded; changes there need a rebuild. User-file saves reload live.
The [demo tour](../crates/myr/docs/playground.md) describes the interactions.

For the smallest configuration example:

```sh
cargo run --locked -p myr --features layout-config --example starter
```

Change the title in `crates/myr/examples/starter/app.myr` and the form defaults in
`crates/myr/examples/starter/main.rs`, then rerun. The layout controls the frame;
`FormSession` handles modal input, and the application applies saved values.
This is a framework example-development exercise, separate from the user
tutorial's independent app.

## Choose focused checks

```sh
just fmt
```

Pick a test covering the changed behavior using the [validation guide](testing.md).
A typical focused Rust check is:

```sh
cargo test --locked -p myr --all-features TEST_FILTER
```

PTY runners accept named workflows and reuse built binaries; use `--build` only
when the executable needs rebuilding. Inspect changed UI output as well as assertions.
Use synthetic data throughout.

`just check` is the full format, Clippy, feature, unit, language-tool, and PTY gate.
Run it for broad validation or a release, not after every small edit. Avoid redundant
builds and full-suite repetitions; [development-loop.md](development-loop.md) explains
how to retain useful confidence with bounded resource use.

## Work on language and editor tools

| Task | Command / guide |
| --- | --- |
| Build workspace binaries and examples | `just build` |
| Test highlighting and terminal rendering | `just test-syntax` |
| Test LSP protocol and real Neovim integration | `just test-lsp` after building the server |
| Generate full framework API docs | `cargo doc --locked -p myr --all-features --open` |
| Export the starter's app catalog | Command below |

```sh
cargo run --locked -p myr --features layout-config --example starter -- --export-catalog /tmp/starter.catalog.json
cargo run --locked -p myr-language --bin myr-config -- check crates/myr/examples/starter/app.myr --catalog /tmp/starter.catalog.json
```

For local Neovim runtime development, add this checkout's `editors/neovim` to
`runtimepath`, then call `require('myr').setup` with an absolute `target/debug/myr-lsp`
path. The canonical runtime and embedded syntax assets share those source files.
Use [user installation](neovim.md) when testing the separately distributed plugin.

The layout runner's `neovim-editor` workflow covers embedded syntax, opt-out,
settings preservation, sync-back, and cleanup. [Catalogs](catalogs.md) describes
the public export API; [distributions](distributions.md) covers asset packaging.

## Review documentation

Follow [documentation style](documentation-style.md). User-facing commands must
work without a source checkout. For a changed quickstart, create an app outside
this workspace, use its actual Git dependency, and build without inherited local
paths, features, lockfiles, or target settings. Run it in a terminal and verify the
expected output and exit behavior.

Check local links and inspect rendered pages at normal reading width. These checks
do not require unrelated Rust tests. Generate [real terminal captures](assets/README.md)
for UI illustrations; keep capture-production notes out of reader-facing captions.

Palette values and swatches are [generated from Rust](assets/README.md#generated-palette-reference).
Use `just docs-palettes` to refresh them and `just check-palettes` to detect drift.
Rustdoc builds the API descriptions directly from source comments.

## Maintain distributions

Build packaged demos with `nix build .#myr-demos`; the flake exposes
`demo-showcase`, `demo-playground`, `demo-layout`, and `demo-background` apps.
The source-independent demo launch path should also be checked from a temporary
working directory.

| Work | Guide |
| --- | --- |
| Export/publish Neovim; package tools | [Distribution maintenance](distributions.md) |
| Compatibility, versioning, release checks | [Release policy](releases.md) |
| Bounded performance experiments | [Measurements](measurements.md) |
| Terminal screenshots | [Capture workflow](assets/README.md) |

## Contributions and licensing

By submitting a contribution for inclusion, you offer it under both the
[MIT License](../LICENSE-MIT) and [Apache License 2.0](../LICENSE-APACHE),
so recipients can choose either. You keep your copyright. Submit only material
you have the right to share. Identify any third-party material, its source
and its license in your pull request and keep its attribution intact.
