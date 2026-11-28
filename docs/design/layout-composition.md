# Independent pane groups

[Contributing](../contributing.md) / [Workspace architecture](../architecture.md) / Design

**Recommendation: add a bounded group-of-grids model in Rust before designing
nested `.myr` syntax.** Flat grids remain the right default for shared edges.
Independent groups become awkward when their boundaries change order on resize.

> [!NOTE]
> This is an investigation and proposal. The public model and `.myr` grammar still
> support flat grids. The nested tree below exists only in the comparison example.

<details>
<summary>Table of contents</summary>

- [The case](#the-case)
- [Compare the results](#compare-the-results)
- [Why the flat workaround grows](#why-the-flat-workaround-grows)
- [Proposed boundaries](#proposed-boundaries)
- [Scope the next change](#scope-the-next-change)
- [Run the experiment](#run-the-experiment)

</details>

## The case

A project browser has a master/detail group beside a summary/activity group:

```text
root: flexible work area | 2-cell gap | fixed sidebar
├── work
│   ├── records     8 rows
│   ├── gap         1 row
│   └── details     remaining rows, minimum 4
└── side
    ├── summary     remaining rows, minimum 4
    ├── gap         1 row
    └── activity    6 rows
```

Each leaf needs at least **24 × 4 outer cells**, including borders. The sidebar
switches between 28 and 40 columns. Only pane geometry changes; the app retains
its table selection, text scroll positions, and active pane.

The prototype recursively composes existing `Layout`/`Grid::targets` allocations.
It adds no allocation algorithm. Internal slots pass rectangles to child grids;
only leaf panes reach the app's widget and focus handling. It does not nest widgets
or create router visits.

## Compare the results

All heights below refer to **content**, excluding the example's three chrome rows.
The work group needs 8 + 1 + 4 = **13 rows**; the side group needs 4 + 1 + 6 = **11**.
Together they should fit in 13.

| Strategy | Definition | 13–15 rows | 16+ rows |
| --- | --- | --- | --- |
| Simple flat grid | Three tracks: fixed 8, flexible, fixed 6; two row gaps | Rejects: fixed tracks and gaps need 16 | Matches the requested geometry |
| Refined flat grid | The same default plus three height-specific variants | Matches nested geometry | Matches nested geometry |
| Nested groups | Root grid plus two independently sized child grids | Fits without variants | Matches flat geometry |

At 13 content rows and an 80-column viewport with a 28-column sidebar:

| Pane | Origin, relative to content | Outer size |
| --- | --- | --- |
| records | 0, 0 | 50 × 8 |
| details | 0, 9 | 50 × 4 |
| summary | 52, 0 | 28 × 6 |
| activity | 52, 7 | 28 × 6 |

At 12 rows, both the refined flat layout and nested groups correctly reject the
undersized detail pane. Nesting does not waive minimum sizes or silently squeeze
content. At 16+ rows the simple flat grid is sufficient; nesting adds no visible
benefit there.

## Why the flat workaround grows

The work divider stays at row 8. The side divider sits at `height − 7`.
They coincide at height 15, and their order reverses below it. A single flat grid
has one ordered set of row boundaries, so it cannot retain both orderings.

The refined fixture supplies separate grids for heights 13, 14 and 15. At heights
13 and 14 it represents the independent gutters with `empty` cells and spans.
Between the dividers, one interval shrinks as the viewport grows; fixed tracks
and positive flexible weights cannot describe that interval in one grid.

**Flat variants are a valid workaround**, and the example verifies equivalent
rectangles. The cost is coupling: changing a group's fixed size or gap requires
reworking the other group's shared tracks and crossing cases. In this app, flat
conditions also include the header/footer height because existing screen variants
use terminal size. Child geometry naturally uses its allocated rectangle.

Other choices have narrower uses:

| Alternative | Good fit | Limitation for this case |
| --- | --- | --- |
| One flat grid with spans | Panes intentionally share boundaries | Cannot preserve the crossing boundaries in one grid |
| Whole-screen variants | A few intentional responsive arrangements | Carries local groups' incidental sizing cases into screen configuration |
| Compute flat tracks in app code | An app needs complete control today | User configuration cannot independently arrange those groups |
| Put both views inside one custom widget | The views form one inseparable interaction | Removes their independent pane placement and focus surfaces |

## Proposed boundaries

These are constraints for a future extension, **not additional behavior proved by
this prototype**. The experiment exercises sizing, retained views and geometry;
it does not implement nested configuration, settings inheritance, or reload.

| Concern | Proposed rule |
| --- | --- |
| Model ownership | `myr-layout` owns validated grids containing pane leaves or layout-only child groups. The runtime binds leaves to existing targets. |
| Identity | Pane names remain case-sensitive catalog identities. Group names are screen-local diagnostic paths, not pane IDs, widgets, or destinations. A pane may appear once per selected tree; mutually exclusive variants may reuse it. |
| Focus | Flatten leaves in first-appearance, depth-first order; groups add no focus stops. Preserve the active pane when it remains visible, otherwise use the first visible leaf. Hosts may retain an explicit traversal order, as this comparison does. |
| Settings | Keep framework → app pane → app screen → user pane → user screen precedence. Groups configure geometry only and introduce no settings cascade. Moving a pane into a group does not change its resolved settings. |
| Responsive conditions | Existing root conditions continue to use terminal size. A group's ordered conditions use its allocated rectangle before arranging children; first match wins. They cannot query siblings or widget data. |
| Minimum sizes | Allocate each grid with the existing track rules, then check descendant pane minima. Report the group path, failing pane/grid, required size and available rectangle. Do not add an implicit constraint solver. |
| Atomic arrangement | Resolve all leaf rectangles before publishing focus areas; a descendant failure must not leave a partial layout interactive. |
| Omitted and floating panes | Flatten membership across all variants for the existing availability/`PaneHost` flow. Preserve retained widgets, optional floats, and the prohibition on simultaneously placing a pane twice. |
| History and data | Resizing, regrouping, and opening an omitted pane create no visits, models, or data requests. |
| Validation | Reject unknown leaves, duplicate active leaves, invalid spans/tracks, and invalid groups before publishing. Bound depth/node count so configurations cannot exhaust recursion. |

The example uses synthetic layout slots to reuse today's leaf-only binder. They
are an adapter for this experiment, **not** the proposed public group API. Groups
must become explicit model entities rather than fake entries in the pane catalog.

## Scope the next change

Start with a **Rust-only shared-model and runtime extension**:

1. Add explicit child-grid composition, validation, source paths, and flattening.
2. Reuse allocation and pane hosting; preserve the flat layout API and its results.
3. Test local responsive selection, atomic failure, retained focus, hidden/floating
   membership, and unchanged settings resolution.
4. Replace this example's private `Node` with the shared API and rerun the comparison.

Keep the current absence-means-inherit and supplied-layout-replaces-all-variants
rules. Any serializable/catalog representation must version an incompatible
shape; older tools must reject unsupported nested catalogs rather than drop groups.
Resolve that distribution boundary before exposing nested catalogs to editors.

A later language/tooling change can decide syntax and update parsing, formatting,
scoped editing, catalogs, and the LSP together. This investigation chooses no
syntax, group-settings inheritance, scripting, reusable cross-screen templates,
or draggable splitter API.

## Run the experiment

From a Myr checkout, in the [contributor shell](../contributing.md#set-up-the-checkout):

```sh
cargo build --locked -p myr --example composition
target/debug/examples/composition
# The same geometry, as plain text without a terminal session:
target/debug/examples/composition --report
```

| Input | Observe |
| --- | --- |
| `1` / `2` / `3` | Simple flat / refined flat / nested geometry |
| Resize to 16–19 terminal rows | Compare 13–16 content rows around the crossing |
| `w` | Switch the sidebar between 28 and 40 cells |
| `j` / `k`, `Tab` / `Shift-Tab`, click a pane | Selection, scroll, and focus survive geometry changes |
| `?` | Open the comparison help |
| `q` | Quit |

Focused checks reuse the built binary:

```sh
cargo test --locked -p myr --example composition
python3 -B crates/myr/tests/composition_pty.py --artifacts /tmp/myr-composition
```

The tests use literal rectangle expectations at the crossing, compare both
sidebar widths and translated origins over content heights 13–40, and check
minimum-size failures and retained views. The PTY workflow compares rendered
bodies while resizing, checks mouse focus, and verifies terminal restoration
in color and monochrome.

**Source:** [geometry](../../crates/myr/examples/composition/geometry.rs) ·
[app](../../crates/myr/examples/composition/main.rs) ·
[focused tests](../../crates/myr/examples/composition/tests.rs)
