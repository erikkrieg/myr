# Help, commands, logs, and history

[Documentation](../guide.md) / Reference / Utility panes

<details>
<summary>Table of contents</summary>

- [Help](#help)
- [Commands](#commands)
  - [Complete destinations without listing every screen as a command](#complete-destinations-without-listing-every-screen-as-a-command)
- [Logs](#logs)
- [History](#history)
- [Settings](#settings)

</details>

**These are framework widgets with app-supplied content.** Register them like other
panes so users can dock them, change their settings, or retain floating defaults.

| Pane | App supplies | Myr supplies |
| --- | --- | --- |
| [Help](#help) | Available actions and context | Grouped help, filtering, scrolling |
| [Commands](#commands) | Commands and destination provider | Input, ranking, completion, activation results |
| [Logs](#logs) | Entry snapshots, source label, collection errors | Styled diagnostics, filtering, anchored scrolling |
| [History](#history) | Stable IDs, titles, context, current flag | Filterable visit list and Jump/Close results |

`HelpPane`, `CommandDialog`, `LogPane` and `HistoryPane<Id>` each provide a
`spec(name, id)` helper to register capabilities and default settings.
Applications put preferred defaults in their embedded `.myr`; user overrides apply
normally. `Presentation` supplies geometry, active/focused state, and theme.
Use `render_content` where offered when the host already draws the pane frame.

> [!IMPORTANT]
> Configuration controls presentation. It does not invent help actions, run
> commands, collect logs, or decide where a history entry navigates.

## Help

Build help from the active keymap and app context, grouped under **focused pane**,
**screen**, and **application**. Pane actions belong to the focused pane, while
pane-navigation shortcuts belong to the screen.

![Contextual help captured from the running Myr playground.](../../../../docs/assets/help.png)

*Real PTY output from the synthetic playground; [capture method](../../../../docs/assets/README.md).*

`HelpPane` preserves the filter and viewport when its content updates. `/` searches
keys, descriptions, task groups, and scopes. Enter retains the filter; Escape
restores the prior filter/position. A Normal-mode close restores originating focus.

Place useful hints in existing UI—pane titles, sort/filter state—and use `?` for
full discovery. The playground avoids a permanent shortcut footer.

## Commands

The shared command table has content-sized names, dim descriptions, and no
header/footer. `CommandMenu::update_commands` preserves the query and surviving
selection; a borrowed `CommandDialog::view` implements `Widget`.

| Key while typing | Behavior |
| --- | --- |
| Up / Down, `Ctrl-k` / `Ctrl-j` | Move the completion selector |
| Tab | Fill the selected completion |
| Enter | Activate, or fill an incomplete destination template |
| Escape | Cancel the current command input |

Names are lowercase words or camelCase identifiers; aliases are exact and checked
for collisions. A single trailing `!` is permitted for app-defined force semantics.
The framework does not decide what force means.

Ranking is **exact expression → prefix → other fuzzy name match → description-only**.
Provider order breaks ties and is retained for an empty query. Providers own
filtering and result limits; do not filter their destination results a second time.

### Complete destinations without listing every screen as a command

Register `Command::go("Open a destination")` to expose `:go` and its `:goto` alias. `ScreenCatalog::complete` supplies destinations:

```text
:go                 → destination definitions
:go document        → matching records / parameter hints
:go document 18     → a concrete route
```

A `Destination` with `route: None` fills input for more parameters; `Some(route)`
activates that attached route. Do not reparse its display label as identity.
The app resolver still validates existence, parameters, and context.

`Command::with_arguments` returns `CommandResult::Invocation(action, arguments)`; commands
without arguments reject extra input. Keep invalid text editable with the host's
error message. Failed navigation leaves history unchanged.

## Logs

Supply snapshots on the event loop; the pane does not subscribe to a logger or
read files. Entries keep host order and host-formatted timestamps.

```rust
use myr::logs::{LogEntry, LogView};

let view = LogView::new(vec![LogEntry {
    id: "read-1".into(),
    timestamp: "2026-01-02T12:00:00Z".into(),
    operation: "documents.load".into(),
    message: "Service unavailable".into(),
    ..LogEntry::default()
}]).with_source("Session diagnostics");
```

`LogView` is the lower-level content view; `LogPane` adds configurable composition.
Retain it between frames and call `update(entries, storage_error)` with stable,
unique IDs as diagnostics arrive.

| While entries change… | Preserved behavior |
| --- | --- |
| Filter active | Query, caret, and matching whole entries |
| Scrolled into an entry | That entry and wrapped line stay anchored |
| Anchor removed by retention | Clamp the old offset to available content |
| At offset zero | New entries remain visible |
| Escape from filter editing | Restore the original anchored viewport |

`/` matches operation/message case-insensitively; it keeps all details of matching
entries. Source labels and collection warnings remain visible even with no matches.
Passing `None` clears a previous storage warning. Empty IDs preserve only numeric
offsets, so use real stable IDs for live updates.

For custom composition, route `mode`, `text`, `paste`, `action`, and `scroll` through
the active input context. `controls` supplies the filter label; `filter_input`
exposes the prompt for host placement. Terminal controls in entries are escaped.

The app owns storage, retention, privacy, timestamps, and collection. See
[background errors](../concepts/background-work.md#report-errors-without-writing-over-the-terminal).

## History

`HistoryPane<Id>` accepts stable entry IDs, titles, route context, and a current
flag. It initially selects the current entry and emits Jump/Close messages.
Your app chooses order and performs navigation; a Myr router is optional.

Use `update` to refresh entries while browsing. It keeps the query and selected
ID, including the selection restored when a filter is cancelled. Use `reset`
to open a fresh list on the current entry after navigating. It clears the query
and keeps the configured settings. Both reject duplicate IDs before changing
the pane. Opening, filtering, or closing the pane does not itself navigate.

Mouse selection focuses first; use the host's normal delayed activation policy.
`history_choices` offers the same presentation for apps building a custom choice dialog.

## Settings

| Composition | Supported presentation settings |
| --- | --- |
| Help, logs, history | `filter.enable`, `filter.location`, `input` |
| Commands | `input` |
| All panes | `title`, `border`, `floating` |

Disabling filtering prevents new filter sessions without breaking an active one.
See [pane settings](../layout.md#settings) and [fixed/floating placement](../recipes/configuration.md#place-utility-panes).
