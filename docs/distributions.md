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

| For | Package | Contents |
| --- | --- | --- |
| Rust app | Pinned `myr` Git dependency | Framework and selected Cargo features |
| Any LSP editor | `myr-lsp` executable | Shared language tools and layout model, no terminal runtime |
| Neovim | Runtime directory or Nix package | Syntax highlighting, filetype detection and standard LSP setup |

## Server

Build the standalone server with `nix build .#myr-lsp`.
The output contains `bin/myr-lsp`; editors launch it with `--stdio`. Nix defines ARM and Intel macOS/Linux outputs. ARM macOS is verified in this
quality pass; other outputs require qualification before release.

Without Nix, use the pinned Rust toolchain and
`cargo install --locked --path crates/myr-lsp --root ~/.local` from a checkout.
This compiles the server and language dependencies, not the TUI framework.
Server installation and plugin installation are independent. No package currently
appears in Mason or a public registry, and no prebuilt cross-platform releases
are promised.

The standalone config CLI is `nix build .#myr-config` (`bin/myr-config`). It
validates, explains and formats `.myr` without the terminal framework.
See [release policy and artifact export](releases.md) for versions, source identity
and distribution checks.

## Neovim

Export only the runtime from a reviewed local commit. Use a new directory
outside the checkout and record the exact source revision.

```sh
revision=$(git rev-parse HEAD)
out=$(mktemp -d) && just dist-neovim "$out/myr.nvim" "$revision"
```

The [exporter](../tools/export-neovim.sh) reads committed Git objects.
It writes the runtime, help, README, both licenses and `SOURCE.json`.
The manifest records the repository, revision, version, catalog format,
minimum versions and SHA-256 hashes. The export uses no network connection.
Use [Neovim setup](neovim.md) for installation.

## Checks

Follow the [source and runtime checks](artifact-checks.md) and the
[release checklist](releases.md). The project distributes source.
The server, CLI and demos are built locally from that source.
