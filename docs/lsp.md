# Language server and formatter

[Home](../README.md) / Editor tools / LSP

<details>
<summary>Table of contents</summary>

- [Available features](#available-features)
- [Add app knowledge](#add-app-knowledge)
- [Format explicitly](#format-explicitly)
- [Protocol boundary](#protocol-boundary)

</details>

**Use `.myr` in a regular editor, without running a terminal app.** `myr-lsp`
implements standard LSP over stdin/stdout. Neovim is the first supported client;
other editors can launch `myr-lsp --stdio` with language ID `myr`.

## Available features

| Feature | What you get |
| --- | --- |
| Diagnostics | Parse errors and warnings on open/change; clear on close |
| Symbols | Pane and screen declarations |
| Completion | Keywords and local pane names |
| Go to definition | Grid references to local pane declarations |
| Hover | Language descriptions |
| Formatting | Whole-document edits for valid source |
| Optional app catalog | Inherited pane completion, merged validation, setting descriptions/constraints |

Incomplete edits retain valid declarations, symbols, and local completions. Recovery
skips malformed declarations and stops after 128 parse errors. Runtime configuration
parsing remains strict: recovered editor state is never published as app configuration.

## Add app knowledge

```sh
myr-lsp --stdio --catalog /path/to/app-catalog.json
```

The catalog is an explicit snapshot loaded at startup; unsupported versions fail
clearly. The server does not execute application code. Custom host validators
remain authoritative, and undescribed JSON5 settings stay open.

See [exporting a catalog](catalogs.md) and [Neovim setup](neovim.md).

## Format explicitly

```sh
myr-config format ui.myr
myr-config format ui.myr --check
```

| Operation | Result |
| --- | --- |
| CLI format | Formatted source on stdout; original file unchanged |
| CLI `--check` | Nonzero exit when formatting is needed; file unchanged |
| LSP formatting | Replacement edit for the client to apply |
| Invalid source | Diagnostic; no formatted replacement |

In Neovim, call `vim.lsp.buf.format()`. Formatting is not forced on save.
The shared formatter uses two-space indentation, expands JSON5 containers, aligns
grid columns, and preserves comments, literal spellings, and declaration order.
It checks that tokens and grid rows are unchanged before returning a replacement.

> [!NOTE]
> The CLI writes to stdout. Do not redirect it onto its input file: the shell would
> truncate that file before the formatter reads it.

## Protocol boundary

The server uses JSON-RPC/LSP framing, UTF-16 positions, and full-document sync.
Obsolete versions are ignored; logs go to stderr, never the protocol stream.
It depends on `myr-language`, without the terminal UI. It never writes configuration
or invokes app commands.
