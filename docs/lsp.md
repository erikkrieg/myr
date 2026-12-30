# Language server and formatter

[Home](../README.md) / Editor tools / LSP

<details>
<summary>Table of contents</summary>

- [Install](#install)
- [Available features](#available-features)
- [Add app knowledge](#add-app-knowledge)
- [Check names](#check-names)
- [Format explicitly](#format-explicitly)
- [Protocol boundary](#protocol-boundary)

</details>

**Use `.myr` in a regular editor, without running a terminal app.** `myr-lsp`
implements standard LSP over stdin/stdout. Neovim is the first supported client;
other editors can launch `myr-lsp --stdio` with language ID `myr`.

## Install

With Nix and flakes enabled, install both tools from the same development branch.

```sh
export MYR_FLAKE='git+https://github.com/erikkrieg/myr.git?ref=main'
nix profile add "$MYR_FLAKE#myr-lsp" "$MYR_FLAKE#myr-config"
myr-lsp --version
myr-config --version
```

For a repeatable installation, replace `?ref=main` with `?rev=` followed by the
full hash of the reviewed commit. Put the profile's `bin` directory on PATH.

<details>
<summary>Install with Cargo instead</summary>

Use Rust 1.90 or newer and Git. Keep both packages on the same revision.

```sh
repo=https://github.com/erikkrieg/myr.git
revision=$(git ls-remote "$repo" refs/heads/main | cut -f1)
cargo install --locked --git "$repo" --rev "$revision" myr-lsp myr-language
myr-lsp --version
myr-config --version
```

Cargo puts both executables in its installation directory. The default
is `~/.cargo/bin`. A local build without a stamped revision reports
`development`. Retain the resolved commit with your lockfile.

</details>

Check that both commands report version `0.1.0` and the same build identity.
Installation leaves your editor configuration alone.

For Neovim, [install the small runtime plugin](neovim.md#install-the-plugin).
Other editors can run `myr-lsp --stdio` with language ID `myr` and extension `.myr`.
The server and CLI do not depend on the terminal UI framework. No Mason package
or prebuilt cross-platform release is currently promised.

## Available features

| Feature | What you get |
| --- | --- |
| Diagnostics | Parse errors and warnings on open/change; clear on close |
| Symbols | Application, pane, and screen declarations |
| Completion | Keywords, local pane names, and `app` settings |
| References | Same-file pane and screen references, including responsive variants |
| Go to definition | Grid references to local panes; `startScreen` to local screens |
| Hover | Language descriptions |
| Formatting | Whole-document edits for valid source |
| Optional app catalog | Startup screen choices, inherited panes, app/widget settings, merged validation and provenance |

Incomplete edits retain valid declarations, symbols, and local completions. Recovery
skips malformed declarations and stops after 128 parse errors. Runtime configuration
parsing remains strict: recovered editor state is never published as app configuration.

## Add app knowledge

```sh
myr-lsp --stdio --catalog /path/to/app-catalog.json
```

Export the catalog before starting the server. An unreadable or unsupported
catalog prevents startup. The server checks the file metadata before each
message. When it detects a replacement, it updates all open documents. If
the new file is invalid, the server logs the error and continues without
catalog features until the file changes again. Re-export the catalog and
request completion or hover to check the replacement.

To include [shared preferences](../crates/myr/docs/layout.md#shared-preferences),
pass `--preferences PATH` alongside `--catalog`. The tools do no automatic
discovery. A missing file contributes no settings. The language server
checks for changes before each incoming message.

```sh
myr-config check ui.myr --catalog app.catalog.json --preferences preferences.myr
myr-config explain ui.myr --catalog app.catalog.json --preferences preferences.myr --app --setting /theme
myr-lsp --stdio --catalog app.catalog.json --preferences preferences.myr
```

The server never runs application code. Custom host validators remain
authoritative, and undescribed JSON5 settings stay open.

See [exporting a catalog](catalogs.md) and [Neovim setup](neovim.md).

## Check names

```sh
myr-config check ui.myr --catalog app.catalog.json
```

Both the CLI and LSP warn when declarations differ only by case:

```text
screen Issues [records]
screen issues [records]
```

The warning on `issues` suggests `Issues` as the existing spelling. The declaration
still creates a distinct screen; **names remain case-sensitive**.

| Situation | Result |
| --- | --- |
| Different case in the same pane or screen namespace | Advisory warning |
| Exact-name override | No additional name warning |
| Pane `Issues` and screen `issues` | Separate namespaces; no warning |
| Repeated grid cells such as `[records records]` | A span, not another declaration |

Without a catalog, the check compares local declarations. With one, it includes
application names and identifies catalog-provided spellings. Comparison uses
Unicode lowercasing, without accent normalization or automatic renaming.

Warnings go to CLI stderr and do not change a successful exit status. Existing
errors still fail validation. The editor shows exact local ranges and related
locations; catalog sources link to their recorded line when a file location is
available, otherwise the message identifies their source. Neither tool rewrites
the file to resolve a warning.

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
