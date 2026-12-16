# Distribution maintenance

[Contributing](contributing.md) / Distributions

For installation, see [standalone tools](lsp.md#install) or [Neovim](neovim.md).
The commands here maintain packages from a Myr source checkout in its development shell.

Myr has one source repository and separate installation units:

<details>
<summary>Table of contents</summary>

- [Server](#server)
- [Neovim](#neovim)
- [Review a private mirror update](#review-a-private-mirror-update)
- [Checks](#checks)

</details>

| For | Package | Contents |
| --- | --- | --- |
| Rust app | Pinned `myr` Git dependency | Framework and selected Cargo features |
| Any LSP editor | `myr-lsp` executable | Shared language tools and layout model, no terminal runtime |
| Neovim | Runtime directory, archive or private mirror | Syntax highlighting, filetype detection and standard LSP setup |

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

See [setup](neovim.md). `nix build .#myr-neovim` produces the same minimal runtime
as the standalone plugin. The Cargo asset crate and tests are excluded.

With Python 3.11 or later, export a reviewed commit without building Rust.
Use a new directory for each export and substitute the full commit for `COMMIT`.

```sh
python3 -B tools/distribute.py neovim /tmp/myr.nvim --revision COMMIT --archive
```

The archive has normalized timestamps
and permissions, both project licenses, a SHA-256 sidecar, and `SOURCE.json` with the source commit and
per-file hashes. Export always reads Git objects, never uncommitted files.

For a direct installation, put the exported directory on Neovim's runtime path.
For example, with the default data directory on macOS or Linux, export straight
to a new native package directory. This path needs no mirror access.

```sh
python3 -B tools/distribute.py neovim ~/.local/share/nvim/site/pack/local/start/myr --revision COMMIT
```

Restart Neovim and open a `.myr` file. Check `:set filetype?` for `myr`.
For LSP support, install the server separately, run `:lua require('myr').setup()`
and check `:checkhealth myr`.

## Review a private mirror update

Use a trusted local Git snapshot of the existing private `erikkrieg/myr.nvim`
mirror. Replace `MIRROR` with its directory. The command reads committed
`refs/heads/main` only and leaves the snapshot untouched. Both the previous
and proposed Myr commits must be available locally.

```sh
python3 -B tools/distribute.py publish-neovim --mirror MIRROR --revision COMMIT --dry-run
```

The default is an offline dry run. The previous tree must match the runtime
regenerated from the source commit recorded in `SOURCE.json`, including the
exact manifest, paths, regular file modes and contents. An extra or missing
file, a changed hash, a symlink or a path collision stops the update.
An identical snapshot needs no action. Otherwise review the destination,
base commit, source commit and complete diff before using the printed token.

> [!WARNING]
> The following command writes to the private mirror. Run it only after
> explicit approval of that diff. Keep credentials and this step out of CI.

```sh
python3 -B tools/distribute.py publish-neovim --mirror MIRROR --revision COMMIT --approve TOKEN
```

The token binds the destination, branch, previous tip, source commit and
generated manifest. The write requires authenticated `gh` access. It checks
the repository URL, private visibility and current `main` tip, then requests
one GitHub commit with that exact parent and only the changed files. It never
deletes paths or force-pushes. Record the returned commit ID.

If the tip changes or the result is uncertain, inspect a fresh snapshot and
repeat the local review. If provenance or inventory checks fail, preserve the
mirror for investigation and use the direct installation above. New mirrors
and inventory migrations require separate review.

## Checks

`python3 -B -m unittest discover -s tools -p 'test_distribute.py'` checks exports,
reproducible archives and mirror safeguards in disposable local Git repositories.
The GitHub responses are simulated. Set `MYR_NVIM_RUNTIME` to an exported runtime directory
when running the Neovim tests to verify that it works without the monorepo on
Neovim's runtime path. `just test-lsp` exercises the separately built server.
