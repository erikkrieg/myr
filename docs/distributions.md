# Distribution maintenance

[Contributing](contributing.md) / Distributions

For installation, see [standalone tools](lsp.md#install) or [Neovim](neovim.md).
The commands here maintain packages from a Myr source checkout in its development shell.

Myr has one source repository and separate installation units:

<details>
<summary>Table of contents</summary>

- [Server](#server)
- [Neovim](#neovim)
- [Checks](#checks)

</details>

| Consumer | Distribution | Contents |
| --- | --- | --- |
| Rust application | Pinned `myr` Git dependency | Framework and selected Cargo features |
| Any LSP editor | `myr-lsp` executable | Shared language/model, no terminal runtime |
| Neovim | Private `erikkrieg/myr.nvim` repository | Syntax, filetype detection and standard LSP setup |

## Server

Build the standalone server with `nix build .#myr-lsp`.
The output contains `bin/myr-lsp`; editors launch it with `--stdio`. Nix defines ARM and Intel macOS/Linux outputs. ARM macOS is verified in this
quality pass; other outputs require qualification before release.

Without Nix, use the pinned Rust toolchain and
`cargo install --locked --path crates/myr-lsp --root ~/.local` from a checkout.
This compiles the server and language dependencies, not the TUI framework.
Server installation and plugin installation are independent. No package currently
appears in Mason or a public registry, and no prebuilt cross-platform releases
are promised. The repository is private and requires Git credentials.

The standalone config CLI is `nix build .#myr-config` (`bin/myr-config`). It
validates, explains and formats `.myr` without the terminal framework.
See [release policy and artifact export](releases.md) for versions, source identity
and distribution checks.

## Neovim

See [setup](neovim.md). `nix build .#myr-neovim` produces the same minimal runtime
as the standalone plugin. The Cargo asset crate and tests are excluded.

Export a reviewed commit without building Rust:

```sh
python3 -B tools/distribute.py neovim /tmp/myr.nvim --revision COMMIT --archive
```

The destination must not already exist. The archive has normalized timestamps
and permissions, a SHA-256 sidecar, and `SOURCE.json` with the source commit and
per-file hashes. Export always reads Git objects, never uncommitted files.

Publish that commit to the existing private distribution repository:

```sh
python3 -B tools/distribute.py publish-neovim --revision COMMIT
```

Publishing requires `gh` and Git credentials. It clones only the small plugin
repository into disposable storage, verifies private visibility and provenance,
then commits generated files and pushes normally (never force-pushes). The
publisher refuses to replace a non-generated repository. Create the private
repository once with `gh repo create erikkrieg/myr.nvim --private`.
All source changes and reviews belong in this monorepo, not the generated copy.

## Checks

`python3 -B -m unittest discover -s tools -p 'test_*.py'` checks exports and
reproducible archives. Set `MYR_NVIM_RUNTIME` to an exported runtime directory
when running the Neovim tests to verify that it works without the monorepo on
Neovim's runtime path. `just test-lsp` exercises the separately built server.
