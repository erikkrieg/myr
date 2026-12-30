# Flow diagrams

[Documentation](../guide.md) / Reference / Flow

**Trace a flow from sources through a shared pool to destinations.** `Flow<Id>`
retains node focus and expansion. Your app supplies the hierarchy, formatted
values, and activation targets.
The widget is available with Myr's default features.

<details>
<summary>Table of contents</summary>

- [Data and state](#data-and-state)
- [Topology and diversions](#topology-and-diversions)
- [Ribbon colors](#ribbon-colors)
- [Updating a diagram](#updating-a-diagram)
- [Interaction](#interaction)

</details>

```rust
use myr::flow::{Flow, Node, Summary};
use myr::render::Color;
use myr::theme::Role;

let flow = Flow::new(
    Summary::new("Processing", vec!["120 received".into(), "90 completed".into()])
        .color(Color::Rgb(66, 165, 245)),
    vec![Node::new("input", "Requests", "120 jobs", Some(120.0)).children(vec![
        Node::new("api", "API", "90 jobs", Some(90.0)),
        Node::new("batch", "Batch", "30 jobs", Some(30.0)),
    ])],
    vec![Node::new("output", "Completed", "90 jobs", Some(90.0))
        .color(Color::Rgb(75, 196, 122))
        .value_role(Role::Positive)],
)?;
```

## Data and state

| Input | Contract |
| --- | --- |
| `Id: Clone + Ord` | Unique across sources, destinations, diversions, and hidden children. Labels may repeat. Activation returns the ID. |
| `label`, `value` | App-formatted text. Copy returns the full label, a tab, and the full value even when clipped. |
| `Some(weight)` | Finite, nonnegative drawing weight. Zero has no band. |
| `None` | Unavailable weight. Supply a value label such as `"unmeasured"` or `"?"`. The node has no proportional band. |
| `value_role` | Theme role for the value, default `Text`. |
| `Node::color` | Color of this node. Children inherit it unless given their own color. Roots default to a theme accent. |
| `Summary` | Title and app-formatted totals. Use `Summary::color` for the shared pool. The default is `Accent2`. |

Ribbon thickness represents weight on one scale across the diagram. Each source
feeds a segment of the central bar, and each destination draws from a segment
on the other side. Expanding a node reveals its children in the adjacent column by default.
With `Flow::align_leaves_to_edges()`, visible sources share the first column and visible
destinations share the last, including branches that split off before the pool.
A collapsed group occupies the outer column until you expand it. Its children then
take the edge, while unrelated groups keep their expansion state.

The widget lays out all expanded nodes on each draw, including offscreen nodes.
Aligning leaves adds routing work for each skipped stage. For a large hierarchy,
start with groups collapsed and reveal the path to a specific ID with
`select(&id)`.

Use one unit for drawing weights, such as jobs per minute, kilowatts, or liters
per second. The two sides may have different totals. The app supplies formatted
values and decides how to describe incomplete measurements.

## Topology and diversions

Incoming trees merge at one pool. Outgoing trees fan out from it. An incoming
node can also send part of its flow directly to a separate destination tree
with `split_out`. That branch stays visible when you collapse the source's
children. The destination can expand independently.

In this irrigation network, the nursery takes 2.25 L/s directly from the intake.
The other 8.5 L/s joins 1.5 L/s from a spring. The app supplies the reservoir
reading independently, including when a meter is offline.

```rust
use myr::flow::{Flow, Node, Summary};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Meter { Intake, Spring, Tank, Nursery, Plot(u16) }

let intake = Node::new(Meter::Intake, "Intake", "10.75 L/s", Some(10.75))
    .split_out(Some(8.5), vec![
        Node::new(Meter::Nursery, "Nursery", "2.25 L/s", Some(2.25)),
    ]);
let mut flow = Flow::new(
    Summary::new("Irrigation", vec![]).pool_caption("Reservoir", "10 L/s"),
    vec![
        intake,
        Node::new(Meter::Spring, "Spring", "1.5 L/s", Some(1.5)),
        Node::new(Meter::Tank, "Rain tank", "offline", None),
    ],
    vec![Node::new(Meter::Plot(4), "Plot 4", "0 L/s", Some(0.0))],
)?;
assert!(flow.select(&Meter::Nursery));
```

Supply the onward weight explicitly. Pass `None` for an unknown reading.
Myr leaves that connection unscaled and never infers a missing remainder.
Use distinct text for an offline meter and a closed valve so both are
recognizable in monochrome.

Each node occupies one position. For cycles, multiple pools, or a destination
shared by several branches, show one junction per view. Have the app map each
local ID to the next view or the original record on activation. Keep totals
and the choice of which links to include in the app.

Both `Flow::new` and `replace` validate the entire hierarchy.

| Error | Cause |
| --- | --- |
| `DuplicateId` | A second node uses the same ID anywhere in the diagram. |
| `InvalidWeight` | A supplied node or onward weight is negative or nonfinite. |
| `InvalidSplit` | An outgoing or diverted node splits again, or the known onward and diverted weights together exceed a known source weight. |

## Ribbon colors

Read each ribbon from left to right. It starts in its source node's color and
ends in its destination's color. A green source feeding a blue pool produces a
green-to-blue ribbon. Each outgoing ribbon then starts blue. Nodes with the same
color have a single-color link.

Group bars use their full node colors. By default, each RGB ribbon endpoint blends 80% of
the adjacent bar color with 20% of the canvas color so the bars stand out. The
ribbon interpolates between these two endpoints. With a terminal-defined
background, the blend uses a dark neutral reference. Monochrome keeps the shapes
and labels.

When the diagram has focus, the selected node's ribbon uses the full source and
destination colors. This highlights the connection to its parent, or to the pool
for a root node. Moving focus to another pane restores the usual blend.

## Updating a diagram

A failed `replace(summary, incoming, outgoing)` leaves the diagram unchanged.
Surviving IDs retain expansion and focus. If the focused ID disappears, focus
moves to the first visible node. If it becomes hidden, focus moves to its
nearest visible ancestor.

`select(&id)` reveals ancestors. `set_expanded(&id, bool)` changes a branch.

For a provisional filter, clone the widget before replacing its nodes. Restore
that clone on cancellation to recover the original focus, expansion, and scroll.
Keep the current widget on acceptance. The app owns when filtering begins and ends.

## Interaction

| Input | Result |
| --- | --- |
| `j` / `k`, Up / Down | Next / previous visible node, incoming tree then outgoing tree |
| `gg` / `G`, Ctrl-U / Ctrl-D | First / last node, half-page movement |
| Right / Left | Expand / collapse; move to first child / parent if already expanded / collapsed |
| Click a group's label, value, bar, or ribbon | Focus the group. If already focused, toggle its children. |
| Space, disclosure click | Toggle children immediately |
| Enter | Emit the focused node ID for the app to handle |
| Click a leaf's label or value | Focus the leaf and emit its ID |
| Click a leaf's bar or ribbon | Focus the leaf |
| Mouse wheel | Scroll without changing focus |
| `y` | Copy the focused label and value through shared pane input |

Use the widget with [`ConfiguredInput`](../recipes/input-routing.md) and draw it
through the pane's `with_widget` method. Its bindings also expose `expand`,
`collapse`, and `toggleChildren` to shared command discovery. Flow leaves
navigation between panes and screens to the host. With the default controls,
Escape requests the parent and Shift+H/J/K/L moves pane focus.

The diagram reads left to right across terminal sizes. When expanded stages
exceed the available width the view follows the focused stage. Labels can be
clipped on screen. Yank copies their full text.

The [Flow example](../../examples/flow.rs) routes both processing jobs and
[irrigation meters](../../examples/flow/irrigation.rs) through the same pane
and input dispatcher. Its `--irrigation` mode shows the meter ID when you open
a node. The app decides what to display for that ID.
