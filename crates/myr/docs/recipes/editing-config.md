# Edit the active configuration

[Documentation](../guide.md) / Recipes / Scoped configuration editing

<details>
<summary>Table of contents</summary>

- [Choose the scope](#choose-the-scope)
- [See what a save writes](#see-what-a-save-writes)
- [Understand the diff rules](#understand-the-diff-rules)
- [Try it in the layout example](#try-it-in-the-layout-example)
- [Integrate it in an app](#integrate-it-in-an-app)

</details>

**Edit what the app is using. Save only what you changed as user overrides.**
The editor opens a scoped, pretty-printed buffer—not the raw user file and not a
wall of commented-out defaults.

## Choose the scope

| Command | Buffer contains | Changes apply to |
| --- | --- | --- |
| `:editConfig` | Application settings, registered panes, and screens | The user configuration as a whole |
| `:editAppConfig` | Effective `app` block | Application settings only |
| `:editPaneConfig` | Focused pane defaults | That pane across screens |
| `:editScreenConfig` | Current screen settings, grid, and variants | That screen |
| `:editScreenPaneConfig` | Focused pane's effective settings on this screen | That pane on this screen |
| `:discardConfig` | No editor; discard a retained failed draft | Only the unsynchronized draft |

Apps register these commands using the integration below; the layout demo includes
them. Application buffers contain the merged `app` block, including custom keys.
Pane-wide buffers exclude screen-specific layers. Screen-pane buffers include them.

[Nested grids](../layout.md#nest-independent-grids) appear as active `group`
declarations, with child sizing and responsive variants. A title-only edit leaves
the tree inherited. Geometry edits replace the whole layout; restoring the
inherited tree removes its override. Unrelated blocks and comments remain intact.

## See what a save writes

Suppose the active pane inherits `border: true` and `title: 'documents'` from the app.
You change only its title in the buffer:

```diff
 pane documents {
   border: true,
-  title: 'documents',
+  title: 'files',
 }
```

The user file receives the changed setting:

```text
pane documents { title: 'files' }
```

**The inherited border is not pinned.** A future app default can still change it.

```mermaid
flowchart LR
    A[Active configuration] --> B[Pretty scoped buffer]
    B --> C[Edit and save]
    C --> D[Compare parsed values with baseline]
    D --> E[Patch only changed user overrides]
    E --> F[Validate and reload]
    classDef edit fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    classDef disk fill:#203b32,color:#d9f5e8,stroke:#8edbb3
    class B,C,D edit
    class E,F disk
```

## Understand the diff rules

| Edit | User-file result |
| --- | --- |
| Leave an inherited value unchanged | No override created |
| Change a setting | Write the changed override |
| Delete a setting from the buffer | Remove its user override; inherit again |
| Set it back to its inherited value | Remove its override |
| Leave an existing explicit override unchanged | Keep it |
| Change whitespace, comments, or property order only | No semantic override change |
| Change a screen grid | Replace its layout and all responsive variants |
| Open and close an untouched buffer | No file creation or modification |

Comparison uses the last **successfully synchronized** baseline. Unrelated file
bytes, comments, sibling panes, symlink targets, and permissions are preserved.
Guidance-comment edits are not persisted. A screen-pane edit cannot alter sibling
settings or the screen's grid.

> [!WARNING]
> An invalid save or concurrent destination change is rejected. The good file and
> layout stay active, and the draft remains available for correction.

Reopen the same scope to recover a failed draft; diagnostics appear as comments
when the editor is closed. Discard that draft before switching scopes. If the user
file itself is invalid, `:editConfig` opens its source for repair in a buffer.

## Try it in the layout example

With Neovim on PATH, Nix with flakes enabled, and SSH access to the private repository:

```sh
EDITOR='nvim -f' nix run 'git+ssh://git@github.com/erikkrieg/myr?ref=main#demo-layout' -- --user-config "$PWD/ui.myr"
```

Run `:editScreenConfig`, change a title, save, and close the editor. Valid changes
sync back and reload. With a floating editor, saves sync while it remains open;
with suspend mode, sync occurs when the editor returns.

| Editor setting | Effect |
| --- | --- |
| Direct `EDITOR=nvim` | Bundled `.myr` highlighting for this buffer by default |
| `TUI_EDITOR_HIGHLIGHT=0` | Disable that injection |
| `TUI_EDITOR_MODE=auto` | Use an existing supported Zellij/Rex host, else suspend |
| `TUI_EDITOR_MODE=suspend` | Always suspend and restore the terminal |

Highlighting respects the user's init/colorscheme and explicit filetype/syntax
choices. Temporary runtime files live beside the draft; no plugin is installed
into personal configuration. See [external editor hosts](external-editors.md).

## Integrate it in an app

`ConfigEditor` manages one session and its `EditBuffer`. Use shared metadata rather
than duplicating command names and scope logic:

1. Register `edit_commands` and use `edit_help` for contextual help. Screen/pane
   commands appear in their corresponding scopes; no hotkeys are invented.
2. Resolve `EditScope::from_command` using the logical pane name captured **before**
   a docked command menu takes focus.
3. Open the session; return its `editor::Request` through `take_editor_request`.
4. Poll for saves, then finish through `editor_finished`. Request reload and
   present validation/editor errors through the app.

Live buffers are checked every 250 ms and require two stable checks. Both floating
and suspended modes perform a final sync, even on a nonzero editor exit. Report the
editor failure separately; do not undo valid saves already synchronized.

`EditScope` supports File, Application, Pane, Screen, and ScreenPane.
`prepare_buffer` creates the active draft; `sync` computes/publishes changes. Legacy `prepare_edit` directly targets
a file and is not the interactive buffer workflow.

For crash recovery, opt into `ConfigEditor::with_recovery` at a private app-chosen
location. See [durable drafts](../../../../docs/config-recovery.md) for locks, conflict
handling, and recovery. These operations never save or discard domain-model drafts.
