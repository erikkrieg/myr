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

| Identity | Example | Meaning |
| --- | --- | --- |
| Screen definition | `ScreenId("document")` | Which template to use |
| Route | `Document { id: 18 }` | Which destination to open |
| History entry | `HistoryEntryId` | Which retained visit to restore |

Use stable model IDs and all required context in routes. A title or filtered row
index is not a reliable identity. History IDs are session-local, not bookmarks.

## Parent navigation is not Back

```mermaid
flowchart TB
    L[Documents] --> A[Document 18]
    L --> B[Document 19]
    A -.->|open related| B
    classDef root fill:#203647,color:#d8f5ff,stroke:#81d4fa
    classDef record fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    class L root
    class A,B record
```

**Parent tree:** both documents belong to Documents.  
**Visit history:** Documents → Document 18 → Document 19.

| From Document 19… | Destination | What happens to view state? |
| --- | --- | --- |
| Normal-mode <kbd>h</kbd> | Documents | Make a parent visit through `goto` |
| Back | Document 18 | Restore the previous visit |
| Pick a visit in `:history` / `:h` | That visit | Restore its retained state |
| <kbd>l</kbd> or <kbd>Enter</kbd> | Current item's destination | Activate through the app's normal open action |

`ScreenCatalog::parent` declares the tree. `Router::ancestry` builds breadcrumbs
and rejects cycles or unregistered parents. Parent navigation works even if that
parent has never been visited; at a root it does nothing.

> [!NOTE]
> These are the default `hl` controls. With
> [`navigationKeys: 'escapeEnter'`](../reference/interaction.md#choose-navigation-keys),
> screen-level Escape requests the parent, unless `backToParent` is `false`.
> Enter first enters a pane, then activates its item. Inside the widget, `h` / `l`
> are local movement. Close a floating task before navigating its screen.

## Use one path for new visits

Table Enter, delayed clicks, navigation labels, parent links, and command
completion all use `Router::goto`; textual destinations can use `goto_input`.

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

For an app with resolved layouts, `layout::ScreenSession` coordinates the active
layout, focus, actions and keymap with your `Router`. Supply a `ScreenSetup`
callback that builds the actions and bindings for a route; optionally use
`.focus(pane_id)` to choose its initial pane.

| Call | Effect |
| --- | --- |
| `ScreenSession::new` | Prepare UI state for the router's current visit |
| `navigate` with `ScreenNavigation::{Goto, Back, Forward, Jump}` | Validate UI setup, navigate, then restore that visit's focus and mode |
| `refresh` | Apply candidate settings to the current visit without adding history |

A failed setup or catalog load leaves the current route and UI intact. Publish a
configuration candidate only after `refresh` succeeds. Close or guard a floating
task and finish or cancel captured pointer input before navigating.

The session's public `screen`, `focus`, `input` and `actions` fields work with
`ConfigView` and configured input composition. Your app still owns the router,
widgets, loading, typed widget settings and save/discard policy. It can continue
using the lower-level APIs when it needs a different activation flow.

Focus is saved by visit ID. Replacing a forward history branch drops its saved
focus alongside those visits; this adds no retention or eviction policy.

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
