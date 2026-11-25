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
never downloads or compiles a server. See [server installation](https://github.com/erikkrieg/myr/blob/main/docs/distributions.md).

For syntax only, omit `opts`. With native Neovim packages, put this runtime in
`pack/local/start/myr` and call `vim.lsp.enable('myr')` to enable the server.

The server uses standard stdio LSP, so other editors can launch `myr-lsp --stdio`
with language ID `myr`. Current services include diagnostics, symbols, completion,
hover, definition navigation and explicit document formatting with
`vim.lsp.buf.format()`. Invalid files are left unchanged; format-on-save is not enabled.

This plugin is maintained in [Myr's monorepo](https://github.com/erikkrieg/myr/tree/main/editors/neovim).
The standalone repository is generated from that source. Changes belong in Myr;
`SOURCE.json` in an exported distribution records its source revision.

Run `:checkhealth myr` for runtime/server diagnostics and `:help myr` for setup,
buffer defaults and troubleshooting. With filetype plugins enabled, untouched
indentation defaults use two spaces; explicit user options are preserved.
