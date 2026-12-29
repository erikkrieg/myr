# Screens, routes, and history

[Documentation](../guide.md) / [Concepts](../architecture.md) / Navigation

<details>
<summary>Table of contents</summary>

- [Give destinations stable identities](#give-destinations-stable-identities)
- [Parent navigation is not Back](#parent-navigation-is-not-back)
- [Use one path for new visits](#use-one-path-for-new-visits)
- [Coordinate configured screens](#coordinate-configured-screens)
- [Keep drafts safe in history](#keep-drafts-safe-in-history)
- [Decide what to retain](#decide-what-to-retain)

</details>

**A route says where to go. A visit remembers what happened there.**

A document details screen is one reusable definition. Document 18 and Document 19
are two destinations using it. Two visits to Document 18 may retain different
scroll positions or drafts.

## Give destinations stable identities

```rust
use myr::screen::{Route, ScreenId};

#[derive(Clone, PartialEq, Eq)]
enum Destination {
    Documents,
    Document { id: u64 },
}

impl Route for Destination {
    fn screen_id(&self) -> ScreenId {
        match self {
            Self::Documents => ScreenId("documents"),
            Self::Document { .. } => ScreenId("document"),
        }
    }
}
```

The app registers those definitions in a `ScreenCatalog`. It supplies parameter
resolution, completion, titles, parent routes, and initial presentation state.

| Identity | Example and use |
| --- | --- |
| Screen definition | `ScreenId("document")` names the template to use |
| Route | `Document { id: 18 }` specifies the destination to open |
| History entry | `HistoryEntryId` identifies the retained visit to restore |

Use stable model IDs and all required context in routes. A title or filtered row
index is not a reliable identity. History IDs are session-local, not bookmarks.

## Parent navigation is not Back

```mermaid
flowchart TB
    accTitle: Two visits under one parent
    accDescr: Documents is the parent of Document 18 and Document 19. Following a link from 18 to 19 changes history without changing the parent.
    L[Documents] --> A[Document 18]
    L --> B[Document 19]
    A -.->|open related| B
    classDef collection fill:#203647,color:#d8f5ff,stroke:#81d4fa
    classDef record fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    class L collection
    class A,B record
```

**Parent tree:** both documents belong to Documents.  
**Visit history:** Documents → Document 18 → Document 19.

| From Document 19… | Destination | What happens to view state? |
| --- | --- | --- |
| <kbd>Esc</kbd> in an idle pane | Documents | Make a parent visit through `goto` |
| Back | Document 18 | Restore the previous visit |
| Pick a visit in `:history` / `:h` | That visit | Restore its retained state |
| <kbd>Enter</kbd> | Current item's destination | Activate through the app's normal open action |

`ScreenCatalog::parent` declares the tree. `Router::ancestry` builds breadcrumbs
and rejects cycles or unregistered parents. Parent navigation works even if that
parent has never been visited; at a root it does nothing.

> [!NOTE]
> By default, Shift+H/J/K/L moves directly between panes. Escape cancels a
> local interaction first. A screen can disable the parent request with
> `backToParent: false`. Choose `hl` for <kbd>h</kbd> to go up and <kbd>l</kbd>
> to open, or `escapeEnter` for a separate screen mode.
> See [navigation controls](../reference/interaction.md#choose-navigation-keys).

## Use one path for new visits

Table Enter, delayed clicks, navigation labels, parent links, and command
completion all use `Router::goto`; textual destinations can use `goto_input`.

For example, in the [layout demo](../recipes/configuration.md#start-with-the-runnable-example),
`:go Spans` and `:goto Spans` open the same screen. `Command::go` registers
`go` and its compatibility alias `goto` as one command. Use the exact lowercase
name followed by whitespace and the destination. The screen catalog interprets
the destination, including parameters and spaces.

To offer this command, pair it with a route-aware `CommandDialog::new` and a
`ScreenCatalog`. Pass the route from `CommandResult::Destination` to the router.
A command-only `CommandDialog::from_commands` has no destination provider.
See [destination completion](../reference/utility-panes.md#complete-destinations-without-listing-every-screen-as-a-command).

For compatibility, a route-aware menu without a registered destination
command still recognizes `:goto` followed by whitespace. A host that registers
only the old `goto` name also accepts only that spelling for arguments. Use
`Command::go` to advertise both spellings with a single completion entry.

```text
resolve destination → validate / construct view state → update history
                              │
                              └─ failure: keep current route, state, and history
```

The catalog's synchronous `load` constructs presentation state. It must not wait
for network or database work. Seed from cached data or start a background read
**after** navigation. See [background work](background-work.md).

Reopening the exact current route is a no-op. Navigation labels compare the full
route, including parameters: a document screen does not highlight the Documents
label merely because Documents is its parent.

## Coordinate configured screens

The embedded definition gives each screen a grid. A user can change the
parent policy on an existing screen [without repeating its grid](../layout.md#embedded-screens-and-overrides).
The setting controls whether Escape requests a parent. Only `ScreenCatalog::parent`
defines where that request goes.

At startup the host chooses the first route and focused pane. It can use
`configuration.start_screen()` and choose a fallback for `None`. The layout
demo tries the configured name, then `Overview`, then the first available screen.
The [starter](../getting-started.md) opens `home` directly and sends keys to
its form. To see a profile change affect input, use a
[configured dispatcher](../recipes/input-routing.md#configure-navigation).

For a configured app, move your router into
[`AppSession::start_with_router`](../recipes/configuration.md#start-with-a-router).
Keep the resulting `RoutedSession<Route, State>` in the app. Its `screen()` and
`current()` describe the same visit. The session holds the history cursor, so
a change of route also prepares the layout, actions, focus and widget settings.

| Task | Use |
| --- | --- |
| Open a document unless it is already current | `ScreenNavigation::Goto(route)` |
| Open a new copy at a heading in the same document | `ScreenNavigation::Visit(route)` |
| Restore a visit | `Back`, `Forward` or `Jump(id)` |
| Update a cursor or draft | `screens.current_state_mut()` |
| Deliver a result by visit ID | `screens.state_mut(id)` returns `None` after eviction |
| Inspect the path or Back availability | `screens.router().ancestry(catalog)` or `screens.router().can_go_back()` |

Pass the navigation choice to `AppSession::navigate`. Finish or cancel a
captured pointer gesture and complete any pending widget edit first. Each
saved focus belongs to one visit. Discarding that visit drops both.

Floating panes block navigation by default. After startup, use
`ui.set_pane_navigation([DETAILS], PaneNavigation::Restore)` to allow a drill
down from Details. Back opens Details in the grid if it fits now, or as a
float if it is still available elsewhere in the layout. Use
`PaneNavigation::Dismiss` for a picker that should close on departure.
`DismissTo(LIST)` also returns focus to the list when the picker occupied a
grid cell. The policy takes effect only after successful navigation. An
independent modal opened with `open_floating` always blocks navigation.

For a temporary interaction within one screen, call
`screens.focus.set_temporary_panes([EDITOR, CONFIRM])` before opening either
pane. Open each pane normally. After cancelling the confirmation, call
`ui.dismiss_pane(&mut screens, CONFIRM)` to resume the draft. Dismissing
`EDITOR` then restores the pane that opened it. Myr tracks pane IDs even
when the confirmation replaces the editor in the only floating slot.
The app still owns the draft, the decision to save and the list selection.

A host that manages its own widget settings can use `RoutedSession::new` and
`RoutedSession::navigate` with an explicit binding callback. A standalone
`Router` remains available for hosts that manage the entire screen themselves.

## Keep drafts safe in history

Back, Forward, and `jump` restore visits without loading a new copy. New navigation
after Back replaces the forward branch.

```text
Before Back:       Documents → Edit 18* → Document 19
After Back twice: [Documents]  Edit 18*    Document 19
New destination:   would discard the forward branch, including Edit 18*

* unsaved draft
```

Opt into `Router::protect_history_with` to identify dirty drafts and pending writes.
The router then rejects navigation that would discard a protected forward visit.
Leaving a protected current visit is allowed because history retains it.

| Operation | History behavior |
| --- | --- |
| Back / Forward / jump | Keep all retained visits |
| Jump to current or stale ID | No-op |
| New visit after Back | Replace forward branch, unless protected |
| Open, filter, or close the history pane | No history change |
| Open/close a floating pane or change focus | No history change |

> [!IMPORTANT]
> The router never saves or discards a draft. The app owns explicit save, discard,
> close, and quit policy—including what force-quit means.

## Decide what to retain

**Per visit:** cursor, filter, scrolling, pane focus, and drafts.  
**Shared by the app:** documents, service caches, persistence, revision checks.

Use `screens_mut` to refresh clean views of a changed model. Check their model
context before updating them, and preserve dirty drafts. Apps may deliberately
reuse presentation state across visits; the playground does so for its root tables.

`Router::history` yields chronological visits with a current flag. IDs are unique
for the router's lifetime, even after branch replacement. The framework
[HistoryPane](../reference/utility-panes.md#history) can display these entries in
host-chosen order; it does not require this router.

**Try it:** [navigation tour](../playground.md#visit-a-record-and-return).
