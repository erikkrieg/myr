# Flow diagrams

[Documentation](../guide.md) / Reference / Flow

**Trace a flow from sources through a shared pool to destinations.** `Flow<Id>` retains node focus and
expansion; your app supplies the hierarchy, formatted values, and activation targets.
The widget is available with Myr's default features.

```rust
use myr::flow::{Flow, Node, Summary};
use myr::ratatui::style::Color;
use myr::theme::Role;

let mut flow = Flow::new(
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
| `Id: Clone + Ord` | Unique across both trees, including collapsed children. Emitted on activation. |
| `label`, `value` | App-formatted text; copied in full even when clipped on screen. |
| `Some(weight)` | Finite, nonnegative drawing weight. Zero has no band. |
| `None` | Unavailable weight. Supply a value label such as `"unmeasured"` or `"?"`. The node has no proportional band. |
| `value_role` | Theme role for the value, default `Text`. |
| `Node::color` | Color of this node. Children inherit it unless given their own color. Roots default to a theme accent. |
| `Summary` | Title and app-formatted totals. Use `Summary::color` for the shared pool. The default is `Accent2`. |

Ribbon thickness represents weight on one scale across the diagram. Each source
feeds a segment of the central bar, and each destination draws from a segment
on the other side. By default, expanding a node reveals its children in the adjacent column.
With `Flow::align_leaves_to_edges()`, visible sources share the first column and visible
destinations share the last, including branches that split off before the pool.
A collapsed group occupies the outer column until you expand it. Its children then
take the edge, while unrelated groups keep their expansion state.
Use one unit for drawing weights, such as jobs per minute, kilowatts, or liters
per second. The two sides may have different totals. The app supplies formatted
values and decides how to describe incomplete measurements.

An incoming node can divert part of its flow before it reaches the pool. In an
irrigation diagram, an intake supplies 10.75 L/s. Of that, 8.5 L/s continues to
the reservoir and 2.25 L/s goes straight to a field. The host can use its own
meter IDs to open readings for either location.

```rust
use myr::flow::Node;

let intake = Node::new(10_u32, "Intake", "10.75 L/s", Some(10.75))
    .split_out(Some(8.5), vec![
        Node::new(21, "Field", "2.25 L/s", Some(2.25)),
    ]);
```

Supply the onward weight explicitly. Known branches and the known onward weight
must fit within a known source weight. The diversion remains visible when its
source's children collapse. Use `Summary::pool_caption` to label the junction.

This model represents trees on either side of one shared pool, with optional
upstream diversions. Each node has one position and one stable ID. Cycles and
arbitrary links between existing branches are outside the model.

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

`replace(summary, incoming, outgoing)` validates the entire candidate before
changing anything. Surviving IDs retain expansion and focus. Removed focus moves
to the first visible node; collapsed focus moves to its nearest visible ancestor.
`select(&id)` reveals ancestors. `set_expanded(&id, bool)` changes a branch.

For a provisional filter, clone the widget before replacing its nodes. Restore
that clone on cancellation to recover the original focus, expansion, and scroll;
keep the current widget on acceptance. The app owns when filtering begins and ends.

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
`collapse`, and `toggleChildren` to shared command discovery. `h`, `l`, Back,
Parent, and Escape remain available to the host.

The diagram reads left to right across terminal sizes. When expanded stages
exceed the available width the view follows the focused stage. Labels can be
clipped on screen. Yank copies their full text.

See the complete [synthetic processing example](../../examples/flow.rs) for pane,
input, and terminal-runner integration.
