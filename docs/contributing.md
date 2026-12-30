# Develop Myr from a checkout

[Contributing](../CONTRIBUTING.md) / Development

To use Myr in another Rust project, start with
[Your first Myr app](../crates/myr/docs/getting-started.md).
To change Myr itself, choose the smallest example that shows the behavior.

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

With Git, HTTPS access to the repository and Nix flakes enabled, run these
commands. For an existing checkout, start at its root with `nix develop`.

```sh
git clone https://github.com/erikkrieg/myr.git
cd myr
nix develop
```

Use this shell for the rest of the guide. It supplies the pinned Rust
toolchain, `just`, Neovim and the validation tools. The smaller `app`
shell is for library consumers. Keep one shell open, keep Cargo caches and
targets local and run builds serially with at most two jobs. See the
[development loop](development-loop.md).

Read the [workspace map](architecture.md) and the applicable `AGENTS.md`
before editing. For a reproducible baseline, record the full source revision
and keep its locks. See [tracking and pins](releases.md#choose-a-revision).

## Run and change examples

| Command | What to exercise |
| --- | --- |
| `just ui-showcase` | Tables, JSON, charts, forms and diagnostics |
| `just ui-playground --rows 10000` | Selection, navigation, commands and periods |
| `just ui-background` | Slow loads, saves, failures and stale results |
| `just ui-shared-data` | Independent views and saves after navigation |
| `just ui-layout --no-user-config` | Embedded layouts without a user file |

For live editing, give the layout demo a disposable path. It otherwise
looks for `myr-demo.myr` in the working directory.

```sh
scratch=$(mktemp -d) && just ui-layout --user-config "$scratch/ui.myr"
```

User-file saves reload live. Embedded `app.myr` changes need a rebuild.
See the [demo tour](../crates/myr/docs/playground.md).

For the profile editor in the [quickstart](../README.md#quickstart), run
the [starter](../crates/myr/examples/starter) with just `layout-config`.

```sh
scratch=$(mktemp -d) &&
  cargo run --locked -p myr --no-default-features --features layout-config \
    --example starter -- --config "$scratch/ui.myr"
```

Edit `ui.myr` in that scratch directory to see live changes.
The [starter](../crates/myr/examples/starter/main.rs) supplies the fields,
validation rule and saved-value display. `App` supplies the screen and controls.

## Choose focused checks

Use the [validation guide](testing.md) to choose a unit test, a rendering
test or a terminal workflow. For example, to check navigation history, run
`cargo test --locked -p myr --all-features --test interaction screens::`.
Reuse built binaries for terminal checks. Inspect the changed UI with
synthetic inputs.

`just fmt` reformats the workspace. Use `cargo fmt --all --check` for a
read-only check. Reserve `just check` for broad validation, including
Clippy, feature combinations, Rust tests, language tools and terminal checks.
See [CI checks](ci.md) for coverage and how to interpret failures.

## Work on language and editor tools

| Task | Command |
| --- | --- |
| Build workspace binaries and examples | `just build` |
| Check highlighting and terminal rendering | `just test-syntax` |
| Test the built server over stdio and in Neovim | `just test-lsp` |
| Open generated framework docs | `cargo doc --locked -p myr --all-features --open` |

To test the [catalog](catalogs.md) with the starter's own settings, run
these commands together.

```sh
scratch=$(mktemp -d) &&
  echo "pane profile { title: 'Contact' }" > "$scratch/ui.myr" &&
  cargo run --locked -p myr --features layout-config --example starter -- \
    --export-catalog "$scratch/starter.json" &&
  cargo run --locked -p myr-language --bin myr-config -- check \
    "$scratch/ui.myr" --catalog "$scratch/starter.json"
```

Expect the check to use the catalog and exit successfully. For local plugin
development, add `editors/neovim` to Neovim's `runtimepath` and point
`require('myr').setup` at the absolute path to `target/debug/myr-lsp`.
The `just test-ui editors` workflow checks embedded syntax,
opt-out, settings preservation and synchronization. Test the
[standalone runtime](neovim.md) separately without the checkout on the path.

## Review documentation

Follow [documentation style](documentation-style.md). Check local links
and inspect the rendered page at reading width. Use
[synthetic terminal captures](assets/README.md) for illustrations.
For visual changes, check alignment and contrast in color and monochrome.
Keep focus and selection visible without color. Regenerate palette swatches
with `just docs-palettes` and check for drift with `just check-palettes`.

For a changed quickstart, compare the starter and guides with
`just build` followed by `"${CARGO_TARGET_DIR:-target}/debug/myr-checks" guides`. The [API review](api-review.md)
covers independent app builds and how to distinguish a local check from a
clean install.

## Maintain distributions

`nix build .#myr-demos` builds five demos. Check `demo-showcase`,
`demo-playground`, `demo-layout`, `demo-background` and `demo-shared-data`
from an empty working directory. Starter, Flow and Measure are Cargo examples.

See [release policy](releases.md), [source and runtime checks](artifact-checks.md)
and [performance measurements](measurements.md).

## Contributions and licensing

Read the [contribution terms](../CONTRIBUTING.md#contributions-and-licensing)
and [title and review rules](commits.md) before submitting.
