# Arrange independent pane groups

[Documentation](../guide.md) / Recipes / Rust grid groups

Use a group when a set of panes needs its own row or column boundaries. For
example, keep records eight rows high on the left and activity six rows high on
the right, letting the two remaining panes grow independently.

> [!NOTE]
> Groups are currently a **Rust API**. The `.myr` grammar remains flat. User files
> can override pane settings or replace an entire nested layout with a flat grid.

<details>
<summary>Table of contents</summary>

- [Build the layout](#build-the-layout)
- [Choose variants locally](#choose-variants-locally)
- [Keep focus and widgets on the leaves](#keep-focus-and-widgets-on-the-leaves)
- [Handle invalid or undersized layouts](#handle-invalid-or-undersized-layouts)
- [Configure and export](#configure-and-export)

</details>

## Build the layout

Register `records`, `details`, `summary`, and `activity` in your app's `PaneCatalog`.
Each should have a minimum outer size of 24 columns by 4 rows for this example.
Add this screen to your `ApplicationDefinition`:

```rust
use myr::layout::{GridSpec, GroupSpec, LayoutSpec, ScreenSpec, Track};

let work = GroupSpec::new(
    "work",
    LayoutSpec::new(
        GridSpec::rows(&[&["records"], &["details"]])
            .with_rows(&[Track::Fixed(8), Track::Flex(1)])
            .with_gaps(0, 1),
    ),
);
let side = GroupSpec::new(
    "side",
    LayoutSpec::new(
        GridSpec::rows(&[&["summary"], &["activity"]])
            .with_rows(&[Track::Flex(1), Track::Fixed(6)])
            .with_gaps(0, 1),
    ),
);
let screen = ScreenSpec::new(
    "workspace",
    LayoutSpec::new(
        GridSpec::rows(&[&["work", "side"]])
            .with_columns(&[Track::Flex(1), Track::Fixed(28)])
            .with_gaps(2, 0)
            .with_group(work)
            .with_group(side),
    ),
);
```

```text
workspace
├── work: remaining width
│   ├── records: 8 rows
│   └── details: remaining height
└── side: 28 columns
    ├── summary: remaining height
    └── activity: 6 rows
```

At **80 × 13 content cells**, this produces:

| Pane | Origin within content | Outer size |
| --- | --- | --- |
| records | 0, 0 | 50 × 8 |
| details | 0, 9 | 50 × 4 |
| summary | 52, 0 | 28 × 6 |
| activity | 52, 7 | 28 × 6 |

`work` and `side` are layout names; do not register them as panes. The app still
renders four widgets. A group may span a filled rectangle, just like a pane.
Use a flat grid when panes should share row and column boundaries.

## Choose variants locally

Each `GroupSpec` contains a regular `LayoutSpec`, including ordered variants:

| Layout | Conditions receive | Selection |
| --- | --- | --- |
| Screen root | Terminal size passed to `arrange` | First matching variant, else default |
| Child group | Rectangle allocated by its parent | First matching variant, else default |

A child condition such as `Condition::Compare(Dimension::Cols, Comparison::Less, 60)`
therefore tests the group's width, even when the terminal is much wider. It cannot
query siblings or widget data. Every grid retains its own tracks and gaps.

## Keep focus and widgets on the leaves

Resolve the screen through your `ApplicationDefinition`. Register its
`layout.panes()` with `Focus`: this returns unique leaves in first-appearance,
depth-first order across the default and all variants, followed by optional floats.
Groups add no focus stops, data models, or history visits.

Arrangement preserves the focused pane if visible; otherwise it chooses the first
visible pane in the host's registered order. An explicit host order is preserved
across responsive changes. Retain the widgets in your app or `PaneHost` as usual.

For [omitted-pane access](omitted-panes.md), use the **same content rectangle** for
all three operations, especially if your screen has header or footer chrome:

| Operation | API |
| --- | --- |
| Arrange visible leaves | `PaneHost::arrange(layout, terminal, area, focus)` |
| Build the pane chooser | `pane_chooser_in(screen, terminal, area, theme)` |
| Focus or open the chosen pane | `PaneHost::open_in(id, layout, terminal, area, focus)` |

`layout.availability_in(terminal, area)` queries the same selected membership.
The older `availability`, `pane_chooser`, and `open` convenience methods assume
the content fills the terminal. Optional floats and leaves omitted by a child
variant use the same retained-widget flow; a visible float is excluded from the
grid until closed.

## Handle invalid or undersized layouts

| Validation rule | Consequence |
| --- | --- |
| Case-sensitive names, unique within a containing grid | A group cannot shadow any catalog pane or have an unused definition |
| Every pane/group span is rectangular | Disconnected or L-shaped spans are rejected |
| Sibling regions reserve their union of descendant leaves | A leaf can recur in alternatives of one layout, but not in sibling groups' alternatives |
| At most 16 child-group levels, 4096 regions, 65536 cells | Counts include all variants; oversized trees are rejected |

The sibling rule is conservative: Myr does not prove whether conditions in two
different groups can overlap. Put alternatives that share a pane in one layout.
Group definitions are owned trees, with no cross-group references or cycles.

The allocator applies fixed tracks, gaps, and flexible weights, then checks leaf
minimum sizes. It does not redistribute sibling space to satisfy a child. A child
failure returns `ArrangeError::Group` with its path, source, allocated rectangle,
and the underlying grid or pane minimum error. All leaf rectangles must succeed
before focus areas are published; failure clears stale hit targets.

## Configure and export

Settings-only user overrides inherit the complete Rust tree. Supplying a `.myr`
grid replaces the whole layout and all its variants. Moving a pane into a group
does not change [setting precedence](../layout.md#override-priority); groups add
no settings layer.

[Catalog version 5](../../../../docs/catalogs.md#nested-layouts-and-compatibility)
exports the complete tree to the CLI and LSP. The tools validate inherited nested
layouts and expose their pane settings without adding nested source syntax.

`:editAppConfig`, `:editPaneConfig`, and `:editScreenPaneConfig` remain available.
`:editScreenConfig` rejects an effective nested layout, and `:editConfig` rejects
a buffer containing one, because `.myr` cannot yet represent it. They leave the
user file unchanged. After an explicit flat replacement, those scopes work again.

**See also:** [comparison example source](../../examples/composition/geometry.rs) ·
[design evidence](../../../../docs/design/layout-composition.md)
