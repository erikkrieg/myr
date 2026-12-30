# Neovim

[Home](../README.md) / Editor tools / Neovim

**Highlight `.myr` files and get diagnostics as you edit.** The plugin is a normal
Neovim runtime; highlighting follows your colorscheme and includes nested JSON5,
comments, quoted pane names, grids, `empty`, and responsive conditions.

<details>
<summary>Table of contents</summary>

- [Install the server](#install-the-server)
- [Install the plugin](#install-the-plugin)
- [Check the connection](#check-the-connection)
- [Config editing inside applications](#config-editing-inside-applications)

</details>

## Install the server

Use the [standalone tools installation](lsp.md#install) to put `myr-lsp` on PATH.
It is separate from the plugin and does not require a Myr source checkout.

## Install the plugin

Use Neovim 0.11 or later for language server support. Choose one method.
Both install the same runtime. Highlighting also works on its own.

### With Nix

Install the runtime into an unused native package slot. This follows
development on `main`. If you use a custom `NVIM_APPNAME`, substitute it
for `nvim` in the directory name.

```sh
(
  set -eu
  dest="${XDG_DATA_HOME:-$HOME/.local/share}/nvim/site/pack/local/start/myr"
  if [ -e "$dest" ] || [ -L "$dest" ]; then
    printf 'Package already exists at %s\n' "$dest" >&2
    exit 1
  fi
  mkdir -p "$(dirname "$dest")"
  nix build --out-link "$dest" \
    'git+https://github.com/erikkrieg/myr.git?ref=main#myr-neovim'
)
```

### With Git

For an installation without Nix, export the runtime from an HTTPS checkout.
Run this in a new directory. The source stays outside Neovim's package tree.

```sh
git clone --branch main --single-branch https://github.com/erikkrieg/myr.git
cd myr
bash tools/export-neovim.sh \
  "${XDG_DATA_HOME:-$HOME/.local/share}/nvim/site/pack/local/start/myr" \
  "$(git rev-parse HEAD)"
```

The exporter needs Bash, Git, `jq`, and either `shasum` or `sha256sum`.
It refuses an existing destination.
To refresh the runtime, export to a fresh directory, check it, then move the
old package out of `pack/*/start` before putting the new one in its place.
Keep the previous revision for rollback.

### Enable the server

After either installation, add this to your `init.lua` for completion and
diagnostics. Omit it if you only want highlighting.

```lua
vim.cmd('packadd myr')
require('myr').setup()
```

If the server is outside PATH, pass
`{ cmd = { '/absolute/path/to/myr-lsp' } }` to `setup`.
For several applications in one checkout, use the
[per-file catalog map](../editors/neovim/README.md#use-different-app-catalogs)
in the same call. The mapping only reads snapshots that you select.

## Check the connection

Restart Neovim. For a Git export, run `:helptags` on its `doc` directory
once, so `:help myr` can find the installed tags. The Nix package includes them.

Open a `.myr` file and run `:checkhealth myr`. It checks runtime files, server
identity, and active LSP state. Type an incomplete declaration to see a diagnostic;
fix it to clear the error. Format explicitly with:

```vim
:lua vim.lsp.buf.format()
```

Use `:help myr` for setup and troubleshooting. With filetype plugins enabled,
untouched indentation defaults use two spaces; explicit user options are preserved.

Formatting is not forced on save. See [LSP features](lsp.md) for navigation and
completion, and [app catalogs](catalogs.md) to teach the server your application's
registered panes and settings.

## Config editing inside applications

Myr bundles syntax files into framework applications. A direct `nvim` command in
`$EDITOR` (or `VISUAL`) loads them for temporary config buffers without installation.
Paths and extra editor arguments are supported. Your init, colorscheme, and explicit
filetype/syntax choices remain intact.

Set `TUI_EDITOR_HIGHLIGHT=0` in the application's environment to disable this
session-only integration. Suspend, Zellij, and Rex use the same command.
This automatic path enables highlighting only; install the plugin and server
above for LSP features.

**Working on the plugin?** Use the [contributor guide](contributing.md#work-on-language-and-editor-tools).
