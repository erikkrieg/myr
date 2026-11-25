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

You need Neovim 0.11 or later and GitHub SSH access to the private
`erikkrieg/myr.nvim` repository. With lazy.nvim, add:

```lua
{
  url = "ssh://git@github.com/erikkrieg/myr.nvim.git",
  main = "myr",
  lazy = false,
  opts = {},
}
```

This fetches only the editor plugin. It does not install the Rust framework source
or server. `opts` calls `require('myr').setup`, enabling the standard `myr` LSP configuration.

If the server is outside PATH, use:

```lua
opts = { cmd = { '/absolute/path/to/myr-lsp' } },
```

For highlighting alone, omit both `main` and `opts`; syntax works without an LSP.
With another plugin manager, load the same repository and call
`require('myr').setup()` after it is on `runtimepath`.

## Check the connection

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
