# Open an external editor

[Documentation](../guide.md) / Recipes / External editors

<details>
<summary>Table of contents</summary>

- [Choose how it opens](#choose-how-it-opens)
- [Pass arguments safely](#pass-arguments-safely)
- [Connect the terminal hooks](#connect-the-terminal-hooks)
- [Separate editing from saving](#separate-editing-from-saving)

</details>

**Use the editor the person already knows.** Myr can open it in the current
Zellij/Rex host, or temporarily suspend the TUI and return afterward.

## Choose how it opens

```mermaid
flowchart TB
    accTitle: Opening an editor
    accDescr: An automatic request uses a supported floating host when available. Otherwise Myr suspends the terminal interface. The app receives the result after the editor closes.
    R[Editor request] --> H{Supported host available?}
    H -->|yes| F[One floating editor in existing tab/window]
    H -->|no| S[Suspend TUI and run editor]
    F --> C[Editor closes]
    S --> C
    C --> U[Resume / report result to app]
```

| Environment variable | Meaning |
| --- | --- |
| `EDITOR` | Preferred editor command; `VISUAL` is the fallback |
| `TUI_EDITOR_MODE` | `auto` (default), `zellij`, `rex`, or `suspend` |
| `TUI_ZELLIJ`, `TUI_REX` | Explicit CLI path |
| `TUI_EDITOR_HIGHLIGHT=0` | Disable bundled highlighting in config buffers |

Unknown modes fall back to suspend. In nested supported hosts, automatic detection
uses the nearest ancestor. tmux and ambiguous ancestry use suspend.

> [!IMPORTANT]
> Floating mode opens a pane in the **existing host session**. It must not launch
> a second Zellij session inside a Myr pane.

## Pass arguments safely

Myr splits the editor setting into arguments. Shell expansion, pipes and
redirection in the setting have no special meaning.

```sh
export EDITOR='nvim -f'
```

Set this before launching your app. For VS Code instead, use:

```sh
export EDITOR='code --wait --goto {file}:{line}:{column}'
```

Try either with the [packaged layout demo](editing-config.md#try-it-in-the-layout-example).
Terminal editors receive `+LINE FILE` by default. `{file}`, `{line}`, and `{column}`
support another editor's location syntax. A GUI editor must wait until editing ends.
Paths are arguments, not interpolated editor code.

Direct `nvim` / `nvim.exe` config sessions get temporary syntax assets after init
and before explicit user command arguments. Wrapper commands are unchanged. For
permanent Neovim and LSP setup, see [editor installation](../../../../docs/neovim.md).

## Connect the terminal hooks

An `editor::Request` carries the command and the chosen open mode.
If your command relies on clearing the environment with `Command::env_clear`,
choose `OpenMode::Suspend`. A floating host reconstructs the environment
from the parent process and explicit variable changes. It cannot detect a
request to clear inherited variables.

With `ConfiguredApplication`, Myr handles configuration and widget editors
automatically. It takes one request at a time, checking the configuration
editor first, then the focused widget, then `app_editor_request`. Each
completion goes to its original owner, including a launch failure.

| If your app needs to | Implement |
| --- | --- |
| Offer a separate file or document edit | `app_editor_request` to return a pending `editor::Request` |
| Refresh a model after that edit | `on_app_editor_finished` with the exit status or I/O error |
| Log the result of a settings edit | `on_config_editor_finished` after Myr syncs the draft and requests a reload |
| Display a fallback notice | `on_editor_notice` |

Keep domain checks in your app. For a file chosen earlier, check its identity
again in `app_editor_request` before handing over the command. If an app-owned
edit belongs to a particular visit, keep its visit ID and protect the visit
from eviction until completion. Pane IDs can repeat across visits.

For a custom terminal host, implement the lower-level hooks on `Application`.

| Hook | Host action |
| --- | --- |
| `take_editor_request` | Hand a pending request to the runtime |
| `editor_finished` | Receive the exit status or error, then validate and apply edits according to app policy |
| `editor_notice` | Show a fallback notice in the UI |
| `take_terminal_command` | Run a command via the legacy path, which always suspends the TUI |

During a floating edit, Myr continues drawing and ticking. Keep the widget alive.
With the standard widget editor, `ScreenSession` blocks changes of visit until
the result returns. Focus can move between panes within that visit.

`Editor::prepare` protects dirty state. Shutdown closes only the editor pane
or block owned by this request.

## Separate editing from saving

For a domain-data editor, returning from `$EDITOR` only updates the draft. The app
parses, validates, and saves explicitly. Failed editor exits and invalid drafts stay
available for retry. `mark_saved` establishes the new clean baseline after success.

The playground demonstrates floating/full-screen previews of the same JSON5 draft.
Its temporary directory is private (0700; files 0600 on Unix), reads are bounded
at 64 KiB, and normal save/discard/shutdown removes the draft. A forced kill can
leave it behind. Scoped config sessions have their own [sync-back flow](editing-config.md).

<details>
<summary><strong>Launch, fallback, and ownership guarantees</strong></summary>

- Zellij targets the originating pane's tab; Rex verifies the originating block/window.
- Host CLI calls capture output and have bounded waits. The editor itself has no fixed deadline.
- Unsupported hosts or failures before a private launch acknowledgement can fall back to suspend.
- Once launch is acknowledged, a later failure is reported without launching a second editor.
- An acknowledgement prevents a delayed host launch from racing with the fallback.
- Floating support requires Unix and UTF-8 command arguments; unsupported commands use suspend.
- The integration was tested with Zellij 0.45.1 and Rex 0.1.0-preview.21 (API revision 18).

</details>

**Related:** [Forms](../reference/interaction.md#forms) · [Scoped config editing](editing-config.md)
