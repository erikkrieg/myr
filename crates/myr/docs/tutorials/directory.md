# Build a team directory with editable notes

[Your first Myr app](../getting-started.md) → Team directory → [Route input](../recipes/input-routing.md)

Turn the profile editor into a directory for a design handoff. You'll find two
teammates, copy their rows and leave a note for one of them. Then you'll change
the layout settings while that note is still a draft.

Keep the starter's `App` and save handler. The first pane now has a table.
Its selected row decides which person's note appears in the second pane.
Myr routes input to the focused pane and supplies Help and Commands.


<details>
<summary>Table of contents</summary>

- [1. Put the form beside a table](#1-put-the-form-beside-a-table)
- [2. Copy the design team](#2-copy-the-design-team)
- [3. Give Cy a draft](#3-give-cy-a-draft)
- [4. Break and repair a live override](#4-break-and-repair-a-live-override)
- [Source trail for other apps](#follow-the-same-ideas-into-other-apps)

</details>

## 1. Put the form beside a table

Start in the Rust project from [the quickstart](../getting-started.md).
Keep its Myr dependency with the `layout-config` feature. Add a second binary
so you can still run the original editor.

```sh
mkdir -p src/bin/directory
```

In that new directory, create [`app.myr`](../../examples/directory/app.myr).
The two names in the grid share a row. Help and commands open above it.

```text
pane people { title: 'People', border: true }
pane details { title: 'Details', border: true }

screen home [people details]
```

Save the contents of both linked files beside `app.myr`. Use the **Raw** view to copy them.

- [`people.rs`](../../examples/directory/people.rs) as `people.rs`. Follow ID
  `83` through the table, the search index and Cy's `FormSession`. That ID
  still identifies Cy when a filter changes the row numbers.
- [`directory.rs`](../../examples/directory/directory.rs) as **`main.rs`**.
  `map_widget` registers the table and turns an activation into a request
  to focus **Details**. `pane` registers a view that changes with the current row.


Use an 80 × 20 terminal and a fresh filename for the optional override.
From the project root, run the new binary.

```sh
cargo run --bin directory -- --config directory.myr
```

Look for **People**, **Details** and **Note for Ada**. Press `j` to move to Bo.
The note changes to **Check the icons**. Type `/zzz` to empty the list.
**No matching person** replaces the note. Press Esc to get Bo back.

Try removing `.layout(include_str!("app.myr"))` and rebuilding. The two
panes still share a row. Without the embedded titles, the borders use
their IDs. Restore the line for the rest of this tutorial.

## 2. Copy the design team

These copy actions replace your clipboard contents if the terminal allows
[OSC 52 clipboard writes](../reference/interaction.md#copy-pane-text).

1. Type `/design` and press Enter. Bo and Cy remain. The
   [picker searches the team as well as the name](../../examples/directory/people.rs).
2. Press `y` to copy Bo's row. The copied cells briefly light up.
3. Press Space, `j`, Space to mark both rows. **Details** follows Cy.
4. Type `:ya`, press Tab to complete **yank**, then press Enter. The command
   pane closes and focus returns to **People**. Paste into an empty scratch
   document. You should get two lines, each with a tab between name and team.

```text
Bo	design
Cy	design
```

Return to **People** and press Esc to clear the marks. If your terminal blocked
the clipboard write, you can still finish the exercise.

Myr discovers `yank` on the focused pane. It restores that pane when the
palette closes, then sends the command to its original target.

## 3. Give Cy a draft

1. Press Shift+L to focus **Details** on the right, then `i`. Check for **INSERT**.
2. Press Ctrl-u, type `queue prints` and press Esc. The field now reads
   `Note for Cy *`. The star marks an unapplied change.
3. Press Shift+H to move focus left. Press `k` to see Bo's original
   note, then `j` and Enter to return to Cy's form. **queue prints** is still
   there. Leave the star in place.

Each person has a stable ID and their own draft. `current_note` uses the
selected ID to find that draft. The Details selector returns a
`WidgetRef::view` so Myr applies the current settings when a different
form appears. `map_widget` keeps the same table throughout.

## 4. Break and repair a live override

Leave the app running. Open a text editor and create `directory.myr` beside
`Cargo.toml`. Myr's `ConfigRuntime` watches this file. The embedded `app.myr`
still supplies the defaults.
Save this override and wait for **Details** to become **Handoff**.

```text
app { theme: 'paper' }
pane details { title: 'Handoff' }
```

With color enabled, the background also turns light. Replace the entire
override with this deliberately misspelled pane name and save again.

```text
app { theme: 'slate' }
screen home [people typo]
```

Look for **Config error** below the panes. **Handoff**, the Paper theme and
Cy's starred draft all survive. Myr rejected the whole edit. Now replace the
file with these two lines and save.

```text
app { theme: 'slate' }
pane details { title: 'Ready' }
```

The error clears. **Ready** appears above `queue prints` and Cy's star remains.
Type `:w` and press Enter. The star disappears. Press `q` to quit. Notes live
in memory for this run. Empty `directory.myr` before repeating the lesson.

`App::run` watches the override. On reload, Myr validates the whole
configuration before applying it to the current widgets. See the
[directory tests](../../examples/directory/tests.rs) for the same
interactions on an in-memory terminal.

## Follow the same ideas into other apps

Continue with [input routing](../recipes/input-routing.md) to trace a key from
the focused widget to the host. For a second screen, follow
[configured navigation and history](../concepts/navigation.md#coordinate-configured-screens).

Start at each app's source file in the separate `myr-apps` repository. The links
open the Myr code that supports each interaction.

| App | File and interaction to trace |
| --- | --- |
| Files | `apps/files/src/main.rs` · Open a directory and go back using [retained visits](../../src/screen.rs). |
| Todo | `apps/todo/src/main.rs` · Follow [row selection](../../src/selection.rs) when opening one task or editing marked tasks. |
| Monitor | `apps/monitor/src/views.rs` · Follow a sample into a refreshed table and inspect [retained table state](../../src/table/session.rs). |
| Myread | `apps/read/src/main.rs` · Follow a document link through [route and history handling](../../src/screen.rs). |
| Paint | `apps/paint/src/views.rs` · Trace [pointer capture](../../src/interaction/input_dispatch.rs) as a stroke leaves the canvas. |
| Particles | `apps/particles/src/main.rs` · Follow a worker wakeup through [background work](../concepts/background-work.md). |
| Sweeper | `apps/sweeper/src/main.rs` · Follow a key through [key bindings](../../src/keys.rs) to a board action. |
