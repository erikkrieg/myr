# myr.nvim

Neovim syntax highlighting and LSP configuration for `.myr` files. Requires
Neovim 0.11+ for the LSP setup helper. Syntax highlighting works independently.

## Install

Use the [Neovim installation guide](https://github.com/erikkrieg/myr/blob/main/docs/neovim.md#install-the-plugin)
to install the runtime from Myr over HTTPS with Nix or Git. If you already
have a runtime export, place it in an unused `pack/local/start/myr`
directory under your Neovim site directory. This README should sit beside
`syntax/` and `lua/`.

For highlighting alone, restart Neovim and open a `.myr` file.
For completion and diagnostics, [install the server](https://github.com/erikkrieg/myr/blob/main/docs/lsp.md#install)
separately, put `myr-lsp` on PATH and add the following to `init.lua`.

```lua
vim.cmd('packadd myr')
require('myr').setup()
```

Pass `{ cmd = { '/absolute/path/to/myr-lsp' } }` to `setup` if the
server is outside PATH. The plugin never downloads or compiles a server.

The server uses standard stdio LSP, so other editors can launch `myr-lsp --stdio`
with language ID `myr`. Current services include diagnostics, symbols, completion,
hover, definition navigation and explicit document formatting with
`vim.lsp.buf.format()`. Invalid files are left unchanged; format-on-save is not enabled.

## Use different app catalogs

With Neovim 0.11+ on macOS or Linux, map each configuration file to an
[exported catalog](https://github.com/erikkrieg/myr/blob/main/docs/catalogs.md)
in your own setup. Use absolute paths. Pass `catalogs` to `setup` in place of the empty call above.

```lua
require('myr').setup({
  catalogs = {
    ['/work/demo/list.myr'] = '/work/catalogs/list.json',
    ['/work/demo/chart.myr'] = '/work/catalogs/chart.json',
  },
})
```

Each buffer gets its own server. Unmatched files keep syntax checks and
framework completions. The plugin never looks for catalogs in a project or
runs an app to generate one. After replacing an export, run
`:lua require('myr').restart()` in that buffer. See `:help myr-catalogs`.

## Support

This plugin is maintained in [Myr's monorepo](https://github.com/erikkrieg/myr/tree/main/editors/neovim).
The standalone repository is generated from that source. Changes belong in Myr;
`SOURCE.json` in an exported distribution records its source revision.

Run `:checkhealth myr` for runtime/server diagnostics and `:help myr` for setup,
buffer defaults and troubleshooting. With filetype plugins enabled, untouched
indentation defaults use two spaces; explicit user options are preserved.
