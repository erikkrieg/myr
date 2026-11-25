# Loading and saving

[Documentation](../guide.md) / [Concepts](../architecture.md) / Background work

<details>
<summary>Table of contents</summary>

- [A read, from click to result](#a-read-from-click-to-result)
- [Reject results that arrive too late](#reject-results-that-arrive-too-late)
- [Put activity in the title](#put-activity-in-the-title)
- [Refresh the right scope](#refresh-the-right-scope)
- [Save without losing the originating draft](#save-without-losing-the-originating-draft)
- [Report errors without writing over the terminal](#report-errors-without-writing-over-the-terminal)

</details>

**Keep the UI responsive while the app does the work.** Myr tracks whether a
result still belongs to the current request; your app runs workers and owns data.

## A read, from click to result

```mermaid
sequenceDiagram
    participant V as View
    participant H as App event loop
    participant W as Worker
    V->>H: Refresh intent
    H->>H: Resource.begin → request ID
    H->>W: Read data (request ID)
    Note over V: Spinner; retain existing data
    W-->>H: Result + request ID
    H->>H: Resource.complete
    H-->>V: Accepted data or error
```

A `Resource<T>` is optional presentation support. It can hold a cached result,
loading timing, and an error for a view. It does not make a domain model belong to
a pane, and it does not start I/O. One pane may display several resources; several
panes may present a shared app-owned model.

## Reject results that arrive too late

```rust
use myr::request::Resource;

let mut resource = Resource::<String>::default();
let old_request = resource.begin();
let current_request = resource.begin();

assert!(!resource.complete(old_request, Ok("Old result".into())));
assert!(resource.complete(current_request, Ok("Current result".into())));
```

| Event | Resource behavior |
| --- | --- |
| Begin a refresh | Keep the previous value; mark a new request current |
| Current read succeeds | Replace the value; clear failure; record completion time |
| Current read fails | Keep the value and expose the error |
| Old, duplicate, or unrelated result arrives | Ignore it |
| Cancel | Invalidate interest in the result |
| Replace with a newer saved value | Invalidate older reads |

> [!WARNING]
> **Cancel is not rollback.** It does not stop a thread or undo a dispatched write.
> Request IDs also do not replace service-side revision checks.

## Put activity in the title

```rust,ignore
let mut pane = Pane::new("documents").focused(focused);
if let Some(status) = LoadStatus::for_resource(&data) {
    pane = pane.title_right(status.line(now, theme));
}
let body = pane.render(frame, area, theme);
```

*Drawing fragment: the host supplies the resource, frame, area, clock, and theme.*

| State | Right title | Body |
| --- | --- | --- |
| Loading / refreshing | Blue spinner, normal label, dim elapsed time | Existing data remains visible |
| Failed | Red `! Failed` | Error plus any retained data |
| Successful / idle / cancelled | No status | Current content |

Request redraws at `LoadingIndicator::INTERVAL` while pending. Use
`LoadingIndicator::for_resource` for activity without a failure badge;
`.elapsed(false)` hides elapsed seconds. The indicator owns no timer.

`last_loaded_at()` means **when this read completed**, not how fresh the source is.
If useful, show it in controls or a footer. Successful loading adds no permanent
Loaded badge. `replace` clears that timestamp; failures and cancellation retain it.
Use `begin_at` / `complete_at` with an explicit clock in tests.

## Refresh the right scope

`Command::refresh` supplies `:refresh` and `:r` for a `RefreshTarget`:

| Target | Host action |
| --- | --- |
| `Pane(id)` | Reload that pane's data |
| `Screen` | Reload the screen's loadable panes |

Register refresh only for views that afford loading. Capture the pane target when
the command UI opens, before focus moves into commands. `Action::Refresh` can also
be bound to a key. Forms and static views do not acquire reload behavior automatically.

## Save without losing the originating draft

A write may finish after the user has navigated elsewhere. Track its origin with
`RequestSlot<HistoryEntryId>`, not whichever pane happens to be focused on completion.

1. Capture the visit ID and model revision when dispatching the save.
2. Reject duplicate submissions; protect the visit from history branch removal.
3. On failure, retain the draft and show the error at its origin.
4. On success, update clean views of that model; preserve other dirty drafts.
5. Close only if the successful save requested it. A background completion must
   not unexpectedly navigate the user to another screen.

The app decides whether leaving a view cancels a read, and whether revisiting it
refreshes. Pending writes require explicit shutdown and discard policy.

## Report errors without writing over the terminal

Show the operation error in the relevant pane; supply diagnostic details to the
[logs pane](../reference/utility-panes.md#logs).

`capture_background_unwind` captures handled worker panics without the normal
terminal output. It retains up to four diagnostics, including location/backtrace,
and includes panics caught inside the operation. Unrelated foreground panics keep
their normal hook.

> [!CAUTION]
> Panic capture does not capture arbitrary stdout/stderr or undo a partial write.
> Redirect child-process streams explicitly and keep persistence transactional where needed.

**Try it:** [background playground](../playground.md#watch-a-load-and-a-save).
The example uses an in-memory service, independent worker requests, a deliberately
slow read, a failed first read, and revision conflicts—without imposing an async runtime.
