# Myr changelog

## Unreleased

The [release policy](docs/releases.md) explains how to pin a revision
and roll back. The changes below apply to the development line.

### Migration notes

- **Layouts.** Replace nested groups and track sizing with flat, equal cells.
  Repeat pane names for rectangular spans and use terminal-size conditions
  for alternate grids. In Rust, use `GridSpec::rows` and `LayoutSpec::variants`.
  Declare optional panes with `floating`. See the [layout guide](crates/myr/docs/layout.md).
- **Settings and colors.** Rename any pane or screen named `app`. That name
  is reserved for application settings. Use `ApplicationDefinition::new`
  and handle `EditScope::Application`. Replace the `chart` color with `accent2`
  and `Role::Chart` with `Role::Accent2`.
  [Four accents](crates/myr/docs/reference/palettes.md#four-accents)
  are available. After saving a [file-backed theme](crates/myr/docs/recipes/themes.md),
  take the candidate from `ConfigSession::take_update`, validate the full
  configuration and call `publish` at a safe boundary.
- **Pane shortcuts.** Move any pane shortcut bound to lowercase `y` to an
  unused key, for example `Y` if available. The pane macro rejects it at
  compile time and runtime declarations return an error. The key belongs
  to yank in Normal and Visual modes.
- **Partial tables.** If the app supplies filtered rows, include fresh
  cells for changed rows in the filter's cancellation snapshot as well as
  changed marks. Rebuild the host projection after Escape. See the
  [two-row example](crates/myr/docs/reference/tables.md).
- **Native paths.** Handle `file_browser::Outcome::Directory(PathBuf)`
  separately from typed `Browse(String)` requests. Keep the native path
  intact. See [file selection](crates/myr/docs/reference/interaction.md#selection-and-files).
- **Tools and recovery.** Re-export [catalogs in format 6](docs/catalogs.md#catalog-compatibility)
  and update the CLI, server and plugin together. Opt-in [draft recovery](docs/config-recovery.md)
  uses version 2. Preserve older drafts and transfer edits to a new buffer.

### Interaction changes

- **[Navigation](crates/myr/docs/concepts/navigation.md).** In the default
  `hl` profile, `h` requests the logical parent and `l` activates. Back
  restores a visit. Use `visit` to revisit a matching route with new state.
  Choose `escapeEnter` or `shiftHjkl` with
  [navigationKeys](crates/myr/docs/reference/interaction.md#choose-navigation-keys).
- **Commands.** Use `Command::go` in a route-aware dialog for both `:go`
  and `:goto`. Keep `:history` and its `:h` alias distinct from the `h` key.
  `Command::refresh` supplies `:refresh` and `:r` for loadable targets.
- **[Tables](crates/myr/docs/reference/tables.md).** Multi-selection defaults
  on. Copy includes hidden marks and falls back to the focused row.
  `multi_select: false` clears marks and visual selection. Preserve hidden
  marked rows when calling `TableSession::replace`. The host decides which
  actions can affect multiple rows.
- **[Flow](crates/myr/docs/reference/flow.md).** Use stable node IDs for
  expansion, focus and activation. `split_out` supports diversions before
  the pool. Clicking an already focused group toggles it. Copy preserves
  full labels and values even when clipped.

### Fixes

- Text editing keeps the cursor on a grapheme boundary after a deletion.
  A paste containing only ignored characters leaves mixed fields unassigned.
- The command picker keeps a visible match across refreshes. A click on the
  input line no longer selects the result beneath it.
- Cancelling a file filter after a directory change cannot restore old rows.
- Scoped configuration edits preserve separators around framework fields.
  A title-only pane patch keeps inherited widget settings, including arrays
  and scalars. Reloads discard results superseded during validation.
- A floating editor status of 126 or 127 retains the draft for recovery
  because the launcher might have failed before the editor started.

### Developer tools

- The [starter](crates/myr/docs/getting-started.md) uses the public API.
  Layout, language, terminal and editor components can be used separately.
- Editor parsing recovers from partial input while runtime validation stays
  strict. The CLI and server support comment-preserving formatting and
  catalog-based explanations of settings. The server reloads a changed
  catalog on the next message and drops stale completions on a failed reload.
- Neovim provides help and health checks. [Standalone export checks](docs/artifact-checks.md)
  cover source identity, manifests and archive contents.
