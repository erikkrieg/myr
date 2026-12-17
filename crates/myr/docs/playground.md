# Explore the demos

[Documentation](guide.md) / Demos

<details>
<summary>Table of contents</summary>

- [Start with three actions](#start-with-three-actions)
- [Visit a record and return](#visit-a-record-and-return)
- [Move focus and change presentation](#move-focus-and-change-presentation)
- [Select and search](#select-and-search)
- [Edit a draft](#edit-a-draft)
- [Watch a load and a save](#watch-a-load-and-a-save)
- [Share data across panes](#share-data-across-panes)
- [Try configuration and periods](#try-configuration-and-periods)

</details>

**Try the interactions before implementing them.** These examples use synthetic,
in-memory data and the same public components as a host application.

Use an interactive terminal and Nix with flakes enabled. Nix fetches Myr
over HTTPS and builds the demos on first use if they are missing from the cache.

Use the flake from `main`, then start the playground:

```sh
export MYR_FLAKE='git+https://github.com/erikkrieg/myr.git?ref=main'
nix run "$MYR_FLAKE#demo-playground"
```

Press Ctrl-c to quit a demo. These examples are optional exploration;
[build your own app](getting-started.md) for the library learning path.

![Running playground with a table, text preview, and bar chart.](../../../docs/assets/playground.png)

**Prefer a compact dashboard?** Run `nix run "$MYR_FLAKE#demo-showcase"` for the API workbench.
Use Shift+H/J/K/L to move between its request table, highlighted response,
latency chart, settings form and filterable diagnostics. The playground
below uses its own bindings for parent and open.
[Browse its Rust and `.myr` source](../examples/showcase).

## Start with three actions

1. Press <kbd>j</kbd> / <kbd>k</kbd> to move the table cursor. The preview follows.
2. Press <kbd>/</kbd>, type `sample`, then Enter. The list and chart use the filtered records.
3. Press <kbd>?</kbd> to see actions for the focused pane, screen, and app.

Escape while filtering restores the previous query and position. Escape from
Normal-mode Help closes it and restores focus. Help itself supports `/` filtering.

## Visit a record and return

| Try | Observe |
| --- | --- |
| Enter on a record | Open that record's screen |
| Open a related record | Visit a sibling record |
| `h` in Normal mode | Return to the example root, the logical parent |
| `:history` or `:h` | Pick a previous visit with its retained state |
| `:go record 18` | Open a parameterized destination in this example |
| `:floatingDetails` | Inspect the record without creating a visit |

`l` activates like Enter. Closing floating details restores focus; Enter there
opens the full record screen. Parent navigation and visit history are distinct:
see the [navigation diagrams](concepts/navigation.md).

## Move focus and change presentation

| Try | Observe |
| --- | --- |
| `T` / `w` in Normal mode | Focus Table / Text preview using the title mnemonic |
| `p`, then `hjkl` or arrows | Enter Pane mode and move focus spatially |
| Tab / Shift-Tab | Cycle focusable panes in this scope |
| `p`, Enter, or Escape in Pane mode | Finish moving focus |
| `1` / `2` | Open Screen Mode / Pane Mode roots |
| `s` on a table | Choose a sortable column and direction |
| Vertical wheel | Scroll the hovered pane without changing keyboard focus |

**Screen Mode** places command/filter input in a reserved screen row.
**Pane Mode** places it on the focused pane's bottom border, retaining both corners.
The two roots have independent data and retain their own selection/filter state.
Only the exact root route highlights its navigation label.

A click selects an enterable row immediately, then opens it after 200 ms.
Intervening input cancels the pending open. Pane chrome only focuses. Use your
terminal's text-selection override (often Shift-drag), or run with `--no-mouse`.

## Select and search

| Keys | Action |
| --- | --- |
| Space | Toggle a persistent mark |
| `V`, motions, Space | Mark an inclusive visual range |
| `gg` / `G`, `Ctrl-d` / `Ctrl-u` | Ends / half-page movement |
| `f` | Open native fuzzy search with results and preview |
| `Ctrl-j` / `Ctrl-k` | Move search or command results while typing |
| Tab into search results, Space | Mark results for multi-selection |

The matcher ranks subsequences using word boundaries and adjacency; it is not typo
correction. Apps may supply another matcher. Actions target marks before the cursor;
the demo's single-record editors reject multiple targets without changing selection.

## Edit a draft

Set `EDITOR` before starting, for example `EDITOR=nvim nix run "$MYR_FLAKE#demo-playground"`.

| Key on a record | Opens |
| --- | --- |
| `e` / `E` | Form in a floating pane / full screen |
| `x` / `X` | External-editor draft preview in a floating pane / full screen |

In a form, `j/k` moves between fields; `i` or Enter edits an input. Try an empty
name or non-numeric page count to see validation. `s`, `:w`, or Save applies the
draft in memory; `:wq` saves and closes only on success.

In an external-editor preview, `e` launches the editor. Returning updates the draft;
`s` validates and applies it. Invalid JSON5 and editor failures keep it available
for retry. See [forms](reference/interaction.md#forms) and [editor hosts](recipes/external-editors.md).

## Watch a load and a save

```sh
nix run "$MYR_FLAKE#demo-background"
```

1. Open **Birch** to watch a deliberately slow, 10-second load.
2. Open **Cedar** to see its first read fail; retry with `:r` / `:refresh`.
3. Edit a record, save, and navigate elsewhere while the write completes.
4. Check the updated name in the record list. Return to the original editor
   through `:history` to see the save confirmation. Inspect failures in `:logs`.

The record example refreshes its focused loadable pane. `:go screenRecord 1`
demonstrates screen-scoped refresh. The title spinner disappears after success;
a failed read keeps the error and any previous data.

<details>
<summary><strong>Failure and conflict exercises</strong></summary>

- `c` cancels interest in a pending read; a late result cannot overwrite newer state.
- `:failSave` makes a save fail while preserving the draft.
- `:externalChange` changes the in-memory service revision to exercise conflict handling.
- `:discard` discards the draft through the host policy.
- `:logs` retains the current filter/scroll position as the host supplies new entries.
- `q` guards unsaved work; Ctrl-c is the demo's force-quit path.

</details>

The example has no application database or imposed async runtime. Its service,
worker scheduling, and revision policy belong to the example host.

## Share data across panes

```sh
nix run "$MYR_FLAKE#demo-shared-data"
```

1. The project table and summary load **one** shared query. Tab changes focus;
   `j/k` moves within that widget.
2. Press `r` in either pane. Both titles show Refreshing. Repeated refreshes during
   that read keep the query count unchanged. Selection, filter, and scroll remain local.
3. Open a project with `e`, press `i`, and edit its name. Escape returns to Normal
   mode; `s` or `:w` saves. Press `2` while saving to visit Priority projects.
4. The completed save updates the shared data without returning you to the editor.
   Press `b` to restore the previous visit, then `e` to see its saved draft.
5. Press Escape to hide the editor. Press `2`, edit a Priority project and leave
   the change unsaved. From Normal mode, press `b` then `2`. The new visit would
   replace your draft. Press `f` for Forward to reopen it, then `s` to save or
   `D` to discard.

Each screen visit retains its own draft. Escape hides it; `D` discards it in the
editor's Normal mode. `?` lists the example's controls. The data is synthetic and
in memory; `q` waits for pending saves, while Ctrl-c forces exit.

See [how the app owns shared queries](concepts/background-work.md#share-a-query-between-views).

## Try configuration and periods

### Live layout

```sh
nix run "$MYR_FLAKE#demo-layout"
```

Try `:panes`, `:editAppConfig`, `:editScreenConfig`, `:reloadConfig` and
`:configErrors`.

The layout demo reads `myr-demo.myr` in your working directory; use
`--user-config /path/to/ui.myr` for another location. App defaults are embedded.

Narrow the layout demo below 100 columns, then run `:panes` to open **notes**.
Press `i` to edit; Escape leaves Insert mode, and another Escape closes the float.
The draft survives resizing and reopening, with no new history visit.
[Add the same interaction to your app →](recipes/omitted-panes.md)

Open `:go Spans` in the layout demo. At 90 columns and 18 rows or more, the
table takes two thirds of the width with notes and summary beside it. Below
18 rows, notes stay beside the table if at least 70 columns are available.
Other narrow layouts stack the table above the summary, or show only the
table below 14 rows. The smallest table fits at 30 × 8. Use `:panes` to
open omitted panes and `:editScreenConfig` to inspect the grids. Resizing
retains filters and note drafts. [Grid reference →](layout.md#grids)

### Period picker

```sh
nix run "$MYR_FLAKE#demo-playground"
```

Open the picker with `:period`. Its presets use the shared select.

The period demo uses a fixed calendar reference of 2026-09-18. Apply or `:wq` saves
and closes; `:w` applies while keeping the picker open.

### Table size and color

**Large table.** Scroll through the cached rows and filter them.

```sh
nix run "$MYR_FLAKE#demo-playground" -- --rows 10000
```

**Empty table.** Inspect the empty state and try the controls.

```sh
nix run "$MYR_FLAKE#demo-playground" -- --rows 0
```

**Monochrome.** Look for the bold and dim text that shows the visual hierarchy.
Check how the demo indicates focus without color.

```sh
nix run "$MYR_FLAKE#demo-playground" -- --no-color
```

**Changing the examples themselves?** See [contributing](../../../docs/contributing.md)
for checkout commands and focused checks.
