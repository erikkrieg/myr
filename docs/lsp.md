# Myr language server

`myr-lsp` uses standard JSON-RPC/LSP framing over stdin/stdout, language ID `myr`,
and UTF-16 positions. It has no Neovim-specific protocol and writes logs only to
stderr. Neovim's built-in client is the first supported integration.

Incomplete edits retain valid declarations, symbols and local completions. Recovery
skips malformed declarations without publishing them as runtime configuration.
Diagnostics are bounded to 128 per document and runtime parsing remains strict.

Implemented: parser diagnostics and warnings on open/change, clearing on close,
document symbols, keyword and local pane-name completion, grid-reference
navigation to local pane declarations, and hover descriptions. Full-document
synchronization is advertised; obsolete document versions are ignored. The server depends on `myr-language`, with no terminal UI dependency. It
uses the same parser and shared layout definitions as the runtime, including JSON5 and application-defined widget
settings. It never writes configuration or invokes application commands.

The server is document-scoped by default. Supply `--catalog PATH` for explicit
application defaults, inherited pane completion, merged layout validation and
optional setting descriptions/constraints. It does not execute application code;
custom host validators remain authoritative. See [catalog export](catalogs.md).
Catalog files are loaded at startup and unknown versions fail clearly.

Formatting is not advertised or implemented. Existing scoped config buffers are
pretty-printed by the framework; a general formatter still needs to preserve
comments and grid semantics. No format-on-save behavior is installed.

## Formatting

`myr-config format FILE` writes formatted source to stdout; `--check` exits
unsuccessfully when changes are needed and never modifies the file. Invalid input
returns a diagnostic without output. Standard LSP document formatting returns
edits only for a valid document; in Neovim use `vim.lsp.buf.format()`.
Formatting is explicit, not forced on save. The shared formatter uses two spaces,
expands JSON5 containers, aligns grid columns and preserves comments, literal
spellings and declaration order. It verifies unchanged tokens and grid rows
before returning a replacement.
