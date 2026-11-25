# Neovim

Myr is a regular runtime plugin: `.myr` buffers use filetype `myr`, and syntax
highlighting follows the editor's colorscheme. Nested JSON5, comments, quoted pane
names, grids, `empty`, and responsive conditions are highlighted.

<details>
<summary>Table of contents</summary>

- [Install](#install)
- [Config editing inside applications](#config-editing-inside-applications)
- [Runtime assets](#runtime-assets)
- [Checks](#checks)

</details>

## Install

The repository is private, so your Git credentials must allow access. With
lazy.nvim and Neovim 0.11 or later:

```lua
{
  "erikkrieg/myr.nvim",
  main = "myr",
  lazy = false,
  opts = {},
}
```

`opts` calls `require('myr').setup`, enabling the standard `myr` LSP configuration.
Build/install the server first from the checkout:

```sh
nix develop
cargo install --locked --path crates/myr-lsp --root ~/.local
```

Put `~/.local/bin` on PATH. Alternatively set
`opts = { cmd = { '/absolute/path/to/myr/target/debug/myr-lsp' } }` after `just build`.
For a native package, symlink `editors/neovim` into
`~/.local/share/nvim/site/pack/local/start/myr`, then call `vim.lsp.enable('myr')`.
Without LSP, install/load the plugin without calling setup; syntax works on its own.
Other editors can launch `myr-lsp --stdio` for language ID `myr` and extension `.myr`.

## Config editing inside applications

Myr also bundles the syntax files into framework applications. A direct `nvim`
command in `$EDITOR` (or `VISUAL`) loads them for temporary config buffers without
installation. Paths and extra editor arguments are supported. User initialization,
colorscheme and explicit filetype/syntax choices remain intact.

Set `TUI_EDITOR_HIGHLIGHT=0` in the application's environment to disable that
session-only integration. Files live beside the private draft and are cleaned up
with it. Suspend, Zellij and Rex use the same command. This automatic path enables
highlighting only; use the plugin setup above to enable LSP features.

## Runtime assets

The canonical runtime is `editors/neovim`, also a small `myr-neovim` asset crate.
Its embedded files stay inside that Cargo package so Git and Nix vendoring work.
The framework and standalone plugin consume the same syntax/filetype files.
Distribution excludes the asset crate and tests; see [distributions](distributions.md).

## Checks

`just test-syntax` checks tokens and a real terminal rendering.
`just test-lsp` checks stdio protocol behavior and a real Neovim LSP connection.
The layout runner's `neovim-editor` workflow covers embedded syntax loading,
opt-out, settings preservation, sync-back, and temporary-file cleanup.

Run `:checkhealth myr` for runtime/server diagnostics and `:help myr` for setup,
buffer defaults and troubleshooting. With filetype plugins enabled, untouched
indentation defaults use two spaces; explicit user options are preserved.
