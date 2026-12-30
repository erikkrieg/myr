# Loading and saving

[Documentation](../guide.md) / [Concepts](../architecture.md) / Background work

<details>
<summary>Table of contents</summary>

- [A read, from click to result](#a-read-from-click-to-result)
- [Reject results that arrive too late](#reject-results-that-arrive-too-late)
- [Load only the latest selection](#load-only-the-latest-selection)
- [Wake the UI from your own worker](#wake-the-ui-from-your-own-worker)
- [Put activity in the title](#put-activity-in-the-title)
- [Refresh the right scope](#refresh-the-right-scope)
- [Save without losing the originating draft](#save-without-losing-the-originating-draft)
- [Report errors without writing over the terminal](#report-errors-without-writing-over-the-terminal)
- [Share a query between views](#share-a-query-between-views)

</details>

**Keep the UI responsive while the app does the work.** Your app owns the data
and chooses which reads can be replaced. Myr can run those reads on a worker
and track which results still matter.

## A read, from click to result

```mermaid
sequenceDiagram
    accTitle: A refresh through the event loop
    accDescr: The app starts a request, shows retained data while the worker runs and accepts only a matching completion.
    participant V as View
    participant H as App event loop
    participant W as Worker
    V->>H: Refresh intent
    H->>H: Resource.begin → request ID
    H->>W: Read data (request ID)
    Note over V: Show spinner and retain existing data
    W-->>H: Result + request ID
    H->>H: Resource.complete
    H-->>V: Accepted data or error
```

A `Resource<T>` holds an optional result, request status, timing, and an error.
The app decides where it lives: a shared query service can own one resource used
by both a table and a summary. Neither consumer needs to own the query or its data.

| State | Owner / lifetime |
| --- | --- |
| Records, revisions, persistence | Application model or service |
| Query keys, cached results, invalidation | Application query layer |
| Selection, filter, scroll, unsaved draft | Widget or retained view |
| Spinner and error placement | Pane presentation |

`Resource` starts no I/O and imposes no cache or async runtime. A view may retain a
snapshot, but removing that view must not decide whether an application write counts.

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

## Load only the latest selection

If you move through twenty files while a preview loads, you want the twentieth
file next. Give that preview a `myr::request::LatestWorker`. Keep independent
workers for unrelated selections. Keep saves and shared queries separate so
changing the selection cannot discard their results.

```rust
use myr::request::{LatestWorker, RequestId, Resource};
use std::{fs, io, path::PathBuf};

struct Preview {
    reader: LatestWorker<RequestId, String>,
    text: Resource<String>,
}

impl Preview {
    fn new() -> io::Result<Self> {
        Ok(Self {
            reader: LatestWorker::new("preview")?,
            text: Resource::default(),
        })
    }

    fn select(&mut self, path: PathBuf) {
        self.reader.submit(self.text.begin(), move |_| fs::read_to_string(path));
    }

    fn tick(&mut self) -> bool {
        let Some((id, result)) = self.reader.poll() else {
            return false;
        };
        self.text.complete(id, result.map_err(|error| error.to_string()))
    }
}
```

Call `select` when the row changes. Call `tick` from every `Application::tick`
or `ConfiguredApplication::on_tick` and include its return value in the redraw
decision. The first poll starts the newest queued read. Later polls collect its
result, or start the next read if the running one was superseded. Myr's terminal
runner wakes for this work. A custom event loop must arrange its own ticks.

The first argument to `submit` stays on the UI thread. It can hold a request ID,
a visit ID, or an action. For example, if Enter should open the file already
being previewed, use `pending_mut()` to change the action and reuse the read.

The closure runs on the worker. Name its argument `cancel` and call
`cancel.check()?` between costly steps to stop early. A blocking call can
still delay the next read. When the selection clears, call `reader.cancel()`
and clear the resource with `text.take()`.

## Wake the UI from your own worker

If your worker streams progress or handles saves, keep its queue and use
`myr::terminal::WakeHandle` to tell Myr when results are ready. A
`LatestWorker` already does this for replaceable reads.

Capture the handle on the thread that will run the terminal. You can do this
during app setup or inside a callback. Send the result **before** waking the UI.

```rust
use myr::terminal::WakeHandle;
use std::sync::mpsc::{self, Receiver};

fn count_words(pages: Vec<String>) -> Receiver<usize> {
    let (tx, rx) = mpsc::channel();
    let ui = WakeHandle::current();
    std::thread::spawn(move || {
        let mut total = 0;
        for page in pages {
            total += page.split_whitespace().count();
            if tx.send(total).is_err() {
                break;
            }
            ui.wake();
        }
    });
    rx
}

fn tick(rx: &Receiver<usize>, displayed: &mut usize) -> bool {
    let Some(latest) = rx.try_iter().last() else {
        return false;
    };
    let changed = *displayed != latest;
    *displayed = latest;
    changed
}
```

Call `tick` from `Application::tick` or `ConfiguredApplication::on_tick`.
Several notifications can share a tick. Here each message contains the
running total, so only the last value matters. For individual events such
as save results, process every message. Return `true` when the screen
needs to change. Keep deadlines for timed events such as the next animation
frame. A handle expires when its runner exits.

The [background example](../../examples/background/worker.rs) wakes the UI
for each reply. Its [app](../../examples/background/main.rs) checks request
IDs and applies the results on the UI thread.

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

A write may finish after the user has navigated elsewhere. Give the operation an
application-owned identity and capture the model revision when dispatching it.
Track the originating draft separately, using a visit or draft ID for UI feedback.

1. Reject duplicate submissions and protect pending drafts from accidental removal.
2. Process the operation result in the application data layer, even if its view is gone.
3. On success, publish the saved model and invalidate affected reads. Refresh clean
   views; preserve other dirty drafts and their base revisions.
4. If the originating draft still exists, update its saved state or attach its error.
5. Close only if the successful save requested it. A background completion must
   not unexpectedly navigate the user to another screen.

For local files, [`myr::persistence::StagedFile`](../../src/persistence.rs)
stages a complete file. Call `commit` with the revision you opened and a
function to read the current revision. Pass `None` to create a file without
overwriting another writer's work.
On `AlreadyExists`, keep the draft and compare it with the latest data before
retrying. Your app chooses the revision and decides which changes can merge.
To prevent simultaneous replacements, have all writers hold the same
exclusive lock across `commit`. Use a stable lock file or directory since
the destination itself changes on save.

The [background example](../../examples/background/main.rs) allows one write at a
time. The app uses a `RequestSlot<()>` to accept that operation's result exactly
once. Each submitting editor keeps the corresponding `RequestId`. A successful
write updates the cache and invalidates older record reads even if the editor
has gone away. Only the matching editor gets a confirmation or failure message.
Opening the same record in a new visit gives it a different editor.

For heavy views, combine `Router::with_history_limit` with
[`protect_history_with`](navigation.md#keep-drafts-safe-in-history). A limit of
ten keeps the ten newest visits, including the current one, plus any older
protected drafts or pending writes. The next successful new visit can release
an older draft after you save or discard it. Back, Forward and jump preserve
the retained visits. History is unlimited by default.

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

## Share a query between views

The [shared-data example](../../examples/shared-data/main.rs) puts a project table
and summary over the same report. Their filters, selection, and scrolling stay
local. Refresh from either pane reloads the report once and updates both.

```mermaid
flowchart TB
    accTitle: One result shared across views
    accDescr: The app queries its service once. The table and summary present that result with independent view state. Edits carry a base revision.
    S[Application service: records and revisions] --> Q[App query: one shared result]
    Q --> T[Table: local selection and filter]
    Q --> M[Summary: local scroll]
    D[Draft: record ID and base revision] --> S
```

| Example module | Responsibility |
| --- | --- |
| [model.rs](../../examples/shared-data/model.rs) | Records, queries, optimistic revision checks; no Myr dependency |
| [data.rs](../../examples/shared-data/data.rs) | Coalesce reads by query key, publish saves, invalidate older reads |
| [worker.rs](../../examples/shared-data/worker.rs) | In-memory service and delayed replies |
| [main.rs](../../examples/shared-data/main.rs) | Route optional feedback to the originating draft after updating data |
| [view.rs](../../examples/shared-data/view.rs) | Project shared data into independently retained widgets |

A saved record updates both cached reports. Old pending reads are invalidated so
they cannot undo the save. Another dirty draft keeps its base revision and receives
a conflict if it later attempts to overwrite the newer record.

If a new visit would replace a draft after Back, the example keeps the current
screen and offers <kbd>f</kbd> for Forward. Follow the history forward to reopen
the protected editor, including any error that arrived while you were away.

These are example application policies, not a required Myr data architecture.
Use your own service, query keys, cache, and executor. [Try the example](../playground.md#share-data-across-panes).
