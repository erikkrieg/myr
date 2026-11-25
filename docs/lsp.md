# Myr language server

`myr-lsp` uses standard JSON-RPC/LSP framing over stdin/stdout, language ID `myr`,
and UTF-16 positions. It has no Neovim-specific protocol and writes logs only to
stderr. Neovim's built-in client is the first supported integration.

Implemented: parser diagnostics and warnings on open/change, clearing on close,
document symbols, keyword and local pane-name completion, grid-reference
navigation to local pane declarations, and hover descriptions. Full-document
synchronization is advertised; obsolete document versions are ignored. The server depends on `myr-language`, with no terminal UI dependency. It
uses the same parser and shared layout definitions as the runtime, including JSON5 and application-defined widget
settings. It never writes configuration or invokes application commands.

The initial server is document-scoped. It does not guess a host application's
catalog or treat a reference absent from the current file as an unknown pane: an
override can legitimately reference an inherited pane. Full merged-layout,
application policy and widget-schema validation remain with the application's
loader/check command. Catalog export and layered workspace validation are future
extensions. Completion is limited to language keywords and declared pane names;
there is no invented schema for custom widgets.

Formatting is not advertised or implemented. Existing scoped config buffers are
pretty-printed by the framework; a general formatter still needs to preserve
comments and grid semantics. No format-on-save behavior is installed.
