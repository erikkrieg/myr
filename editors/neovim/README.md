# myr.nvim

Neovim syntax highlighting and LSP configuration for `.myr` files. Requires
Neovim 0.11+ for the LSP setup helper. Syntax highlighting works independently.

With lazy.nvim:

```lua
{
  "erikkrieg/myr.nvim",
  main = "myr",
  opts = {},
}
```

The repository is private; Git needs authenticated access. Install `myr-lsp`
separately and put it on PATH, or set `opts.cmd` to its absolute path. The plugin
never downloads or compiles a server. See [server installation](https://github.com/erikkrieg/myr/blob/main/docs/lsp.md#install).

For syntax only, omit `opts`. With native Neovim packages, put this runtime in
`pack/local/start/myr` and call `vim.lsp.enable('myr')` to enable the server.

The server uses standard stdio LSP, so other editors can launch `myr-lsp --stdio`
with language ID `myr`. Current services include diagnostics, symbols, completion,
hover, definition navigation and explicit document formatting with
`vim.lsp.buf.format()`. Invalid files are left unchanged; format-on-save is not enabled.

## Use different app catalogs

With Neovim 0.11+ on macOS or Linux, map each configuration file to an
[exported catalog](https://github.com/erikkrieg/myr/blob/main/docs/catalogs.md)
in your own setup. Use absolute paths. With lazy.nvim, put `catalogs` in `opts`.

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
