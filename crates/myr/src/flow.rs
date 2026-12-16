//! Interactive Sankey diagrams for flows through a shared pool.
//!
//! The app supplies labels, values and report totals. Drawing weights determine
//! ribbon thickness. Nodes with missing weights remain visibly unscaled.
//!
//! ```
//! use myr::flow::{Flow, Node, Summary};
//! let mut flow = Flow::new(
//!     Summary::new("Processing", vec!["120 received".into()]),
//!     vec![Node::new("input", "Requests", "120 jobs", Some(120.0))],
//!     vec![Node::new("output", "Completed", "90 jobs", Some(90.0))],
//! )?;
//! assert!(flow.select(&"output"));
//! # Ok::<(), myr::flow::Error>(())
//! ```
mod geometry;
mod render;
#[cfg(test)]
mod tests;

use crate::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    scroll::ScrollState,
    theme::Role,
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Color,
};
use std::{collections::BTreeSet, time::Instant};

/// A presentation node. IDs must be unique across both trees, including hidden children.
#[derive(Clone, Debug)]
pub struct Node<Id> {
    /// Stable key for focus, expansion and the message emitted on activation.
    pub id: Id,
    /// Node name, copied in full even when the caption is clipped.
    pub label: String,
    /// Formatted text shown below the name and copied after a tab.
    pub value: String,
    /// Finite nonnegative drawing weight; `None` means unavailable, not zero.
    pub weight: Option<f64>,
    /// Semantic style for the formatted value; defaults to [`Role::Text`].
    pub value_role: Role,
    /// Bar color, also used to tint attached ribbons. Children inherit this color.
    pub color: Option<Color>,
    /// Children in display order. An empty list hides the expansion control.
    pub children: Vec<Node<Id>>,
    /// An optional fork on the outgoing face of an incoming node.
    pub split: Option<Split<Id>>,
}

/// A branch to destinations before the common pool.
#[derive(Clone, Debug)]
pub struct Split<Id> {
    /// Drawing weight continuing to the parent or pool. None means unavailable.
    pub onward_weight: Option<f64>,
    /// Destination roots remain visible with their source; their children expand normally.
    pub destinations: Vec<Node<Id>>,
}
impl<Id> Node<Id> {
    /// Create a leaf with a formatted `value` and a separate weight for ribbon thickness.
    /// Use the same units across the diagram, or `None` for an unscaled node.
    /// `Flow::new` and `Flow::replace` validate the ID and weight.
    pub fn new(
        id: Id,
        label: impl Into<String>,
        value: impl Into<String>,
        weight: Option<f64>,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            value: value.into(),
            weight,
            value_role: Role::Text,
            color: None,
            children: vec![],
            split: None,
        }
    }
    /// Replace the children. They feed an incoming node or receive flow from an outgoing node.
    pub fn children(mut self, children: Vec<Self>) -> Self {
        self.children = children;
        self
    }
    /// Divide the outgoing face of this incoming node between its parent and
    /// independent destinations. Supply the onward weight explicitly, including
    /// when unavailable. Collapsing upstream children preserves the split.
    pub fn split_out(mut self, onward_weight: Option<f64>, destinations: Vec<Self>) -> Self {
        self.split = Some(Split {
            onward_weight,
            destinations,
        });
        self
    }
    fn destinations(&self) -> &[Self] {
        self.split
            .as_ref()
            .map_or(&[], |s| s.destinations.as_slice())
    }
    /// Style the value independently of the label and bar. Defaults to `Role::Text`.
    pub fn value_role(mut self, role: Role) -> Self {
        self.value_role = role;
        self
    }
    /// Set the bar color and the adjoining ends of its ribbons. Descendants inherit
    /// this color until they set their own. Monochrome themes ignore it.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

/// Heading and formatted metrics above the diagram, with optional styling for its junction.
#[derive(Clone, Debug)]
pub struct Summary {
    /// Heading shown in bold above the metrics.
    pub label: String,
    /// Formatted metrics that share a row when they fit and wrap between entries.
    pub lines: Vec<String>,
    /// Optional label and formatted value shown beside the common junction.
    pub pool_caption: Option<(String, String)>,
    /// Color of the shared pool at the junction of incoming and outgoing ribbons.
    pub color: Option<Color>,
}
impl Summary {
    /// Create a heading and metrics with the default pool color and no pool caption.
    pub fn new(label: impl Into<String>, lines: Vec<String>) -> Self {
        Self {
            label: label.into(),
            lines,
            pool_caption: None,
            color: None,
        }
    }
    /// Label the bar where incoming flows merge and outgoing flows split.
    pub fn pool_caption(mut self, label: impl Into<String>, value: impl Into<String>) -> Self {
        self.pool_caption = Some((label.into(), value.into()));
        self
    }
    /// Override `Role::Accent2` for the pool bar and its ribbon endpoints in color mode.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}
/// Why `Flow::new` or `Flow::replace` rejected the supplied trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// An ID occurs more than once across the trees, hidden children or split destinations.
    DuplicateId,
    /// A node or onward weight is negative, infinite or `NaN`.
    InvalidWeight,
    /// A split lies outside the incoming tree, or its known onward and destination
    /// weights together exceed the known source weight.
    InvalidSplit,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::DuplicateId => "Flow node IDs must be unique",
            Self::InvalidWeight => "Flow weights must be finite and nonnegative",
            Self::InvalidSplit => {
                "Only incoming nodes can split, and known branches must fit their source weight"
            }
        })
    }
}
impl std::error::Error for Error {}

#[derive(Clone)]
struct Hit<Id> {
    id: Id,
    row: Rect,
    disclosure: Rect,
    text: Rect,
}
#[derive(Clone)]
struct RibbonHits<Id> {
    area: Rect,
    ids: Vec<Id>,
    cells: Vec<usize>,
}
impl<Id> RibbonHits<Id> {
    fn clear(&mut self) {
        self.area = Rect::default();
        self.ids.clear();
        self.cells.clear();
    }
    fn at(&self, p: Position) -> Option<&Id> {
        if !self.area.contains(p) {
            return None;
        }
        let index = usize::from(p.y - self.area.y) * usize::from(self.area.width)
            + usize::from(p.x - self.area.x);
        self.ids.get(*self.cells.get(index)?)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Branch {
    Incoming,
    Outgoing,
    Destination,
}
impl Branch {
    fn step(self) -> i32 {
        if self == Self::Incoming { -1 } else { 1 }
    }
}
struct Visible<'a, Id> {
    node: &'a Node<Id>,
    parent: Option<usize>,
    stage: i32,
    branch: Branch,
}
fn flatten<'a, Id: Ord>(
    nodes: &'a [Node<Id>],
    expanded: &BTreeSet<Id>,
    branch: Branch,
    stage: i32,
    parent: Option<usize>,
    out: &mut Vec<Visible<'a, Id>>,
) {
    for node in nodes {
        let index = out.len();
        out.push(Visible {
            node,
            parent,
            stage,
            branch,
        });
        if expanded.contains(&node.id) {
            flatten(
                &node.children,
                expanded,
                branch,
                stage + branch.step(),
                Some(index),
                out,
            );
        }
        if let Some(split) = &node.split {
            flatten(
                &split.destinations,
                expanded,
                Branch::Destination,
                stage + 1,
                Some(index),
                out,
            );
        }
    }
}
fn visible<'a, Id: Ord>(
    incoming: &'a [Node<Id>],
    outgoing: &'a [Node<Id>],
    expanded: &BTreeSet<Id>,
) -> Vec<Visible<'a, Id>> {
    let mut result = vec![];
    flatten(incoming, expanded, Branch::Incoming, -1, None, &mut result);
    flatten(outgoing, expanded, Branch::Outgoing, 1, None, &mut result);
    result
}
fn path<'a, Id: PartialEq>(nodes: &'a [Node<Id>], id: &Id) -> Option<Vec<&'a Node<Id>>> {
    for node in nodes {
        if &node.id == id {
            return Some(vec![node]);
        }
        if let Some(mut path) = path(&node.children, id).or_else(|| path(node.destinations(), id)) {
            path.insert(0, node);
            return Some(path);
        }
    }
    None
}
fn validate<Id: Clone + Ord>(
    nodes: &[Node<Id>],
    ids: &mut BTreeSet<Id>,
    incoming: bool,
) -> Result<(), Error> {
    for node in nodes {
        if !ids.insert(node.id.clone()) {
            return Err(Error::DuplicateId);
        }
        if node.weight.is_some_and(|w| !w.is_finite() || w < 0.0) {
            return Err(Error::InvalidWeight);
        }
        validate(&node.children, ids, incoming)?;
        if let Some(split) = &node.split {
            if !incoming {
                return Err(Error::InvalidSplit);
            }
            if split
                .onward_weight
                .is_some_and(|w| !w.is_finite() || w < 0.0)
            {
                return Err(Error::InvalidWeight);
            }
            validate(&split.destinations, ids, false)?;
            if let Some(gross) = node.weight {
                let mut used = 0.0;
                let mut count = 0_usize;
                for weight in split
                    .destinations
                    .iter()
                    .filter_map(|n| n.weight)
                    .chain(split.onward_weight)
                {
                    if gross == 0.0 && weight > 0.0 {
                        return Err(Error::InvalidSplit);
                    }
                    if weight > 0.0 {
                        used += weight / gross;
                        count += 1;
                    }
                }
                if used > 1.0 + f64::EPSILON * count as f64 {
                    return Err(Error::InvalidSplit);
                }
            }
        }
    }
    Ok(())
}

/// Retains expansion and node focus, independently of pane placement or application data.
///
/// Click a group to focus it, then click it again to toggle its children.
/// Space and the disclosure toggle children directly. Left/Right collapse/expand.
/// Enter emits the focused node ID. Clicking a leaf label emits the leaf ID.
/// `h`, Parent, Back and Escape are not consumed.
/// Yank copies the focused node's full label and formatted value.
///
/// Ribbons merge from incoming nodes and split toward outgoing nodes. Ribbon thickness
/// represents drawing weight. Expanding a branch reveals the next stage. Narrow
/// views follow the focused stage horizontally.
/// Clone the widget to snapshot presentation and interaction state before a
/// provisional filter; restore that snapshot if the app cancels the filter.
#[derive(Clone)]
pub struct Flow<Id> {
    summary: Summary,
    incoming: Vec<Node<Id>>,
    outgoing: Vec<Node<Id>>,
    expanded: BTreeSet<Id>,
    selected: Option<Id>,
    scroll: ScrollState,
    follow: bool,
    edge_leaves: bool,
    area: Rect,
    hits: Vec<Hit<Id>>,
    ribbons: RibbonHits<Id>,
}
impl<Id: Clone + Ord> Flow<Id> {
    /// Build a diagram with all groups collapsed. Focus starts on the first incoming
    /// root, falling back to the first outgoing root. Both trees may be empty.
    /// Return an error for duplicate IDs, invalid weights or invalid splits,
    /// including those in hidden branches.
    pub fn new(
        summary: Summary,
        incoming: Vec<Node<Id>>,
        outgoing: Vec<Node<Id>>,
    ) -> Result<Self, Error> {
        let mut flow = Self {
            summary: Summary::new("", vec![]),
            incoming: vec![],
            outgoing: vec![],
            expanded: BTreeSet::new(),
            selected: None,
            scroll: ScrollState::default(),
            follow: true,
            edge_leaves: false,
            area: Rect::default(),
            hits: vec![],
            ribbons: RibbonHits {
                area: Rect::default(),
                ids: vec![],
                cells: vec![],
            },
        };
        flow.replace(summary, incoming, outgoing)?;
        Ok(flow)
    }
    /// Place each visible source at the first stage and each visible destination at the last.
    /// Collapsed groups take the same positions as leaves until their children are shown.
    pub fn align_leaves_to_edges(mut self) -> Self {
        self.edge_leaves = true;
        self.reconcile();
        self
    }
    /// Validate before replacing presentation. Retain surviving expansion IDs and focus;
    /// hidden focus moves to its nearest visible ancestor, removed focus to the first node.
    pub fn replace(
        &mut self,
        summary: Summary,
        incoming: Vec<Node<Id>>,
        outgoing: Vec<Node<Id>>,
    ) -> Result<(), Error> {
        let mut ids = BTreeSet::new();
        validate(&incoming, &mut ids, true)?;
        validate(&outgoing, &mut ids, false)?;
        self.summary = summary;
        self.incoming = incoming;
        self.outgoing = outgoing;
        self.expanded.retain(|id| ids.contains(id));
        self.reconcile();
        Ok(())
    }
    /// Borrow the focused node's ID, or `None` when both trees are empty.
    pub fn selected(&self) -> Option<&Id> {
        self.selected.as_ref()
    }
    /// Reveal ancestors and focus a node; unknown IDs leave the view unchanged.
    pub fn select(&mut self, id: &Id) -> bool {
        let Some(path) = path(&self.incoming, id).or_else(|| path(&self.outgoing, id)) else {
            return false;
        };
        for pair in path.windows(2) {
            if pair[0].children.iter().any(|child| child.id == pair[1].id) {
                self.expanded.insert(pair[0].id.clone());
            }
        }
        self.selected = Some(id.clone());
        self.reconcile();
        true
    }
    /// Check the saved expansion state, even when a collapsed ancestor hides this node.
    pub fn is_expanded(&self, id: &Id) -> bool {
        self.expanded.contains(id)
    }
    /// Change a branch's expansion; returns false for leaves, unknown IDs, or no change.
    pub fn set_expanded(&mut self, id: &Id, expanded: bool) -> bool {
        let Some(nodes) = path(&self.incoming, id).or_else(|| path(&self.outgoing, id)) else {
            return false;
        };
        if nodes.last().unwrap().children.is_empty() {
            return false;
        }
        let changed = if expanded {
            self.expanded.insert(id.clone())
        } else {
            self.expanded.remove(id)
        };
        if changed {
            self.reconcile();
        }
        changed
    }
    fn reconcile(&mut self) {
        let nodes = visible(&self.incoming, &self.outgoing, &self.expanded);
        if !nodes
            .iter()
            .any(|n| Some(&n.node.id) == self.selected.as_ref())
        {
            self.selected = self
                .selected
                .as_ref()
                .and_then(|id| path(&self.incoming, id).or_else(|| path(&self.outgoing, id)))
                .and_then(|path| {
                    path.into_iter()
                        .rev()
                        .find(|n| nodes.iter().any(|v| v.node.id == n.id))
                })
                .or_else(|| nodes.first().map(|n| n.node))
                .map(|n| n.id.clone());
        }
        self.follow = true;
        self.hits.clear();
        self.ribbons.clear();
    }
    fn move_by(&mut self, action: Action, count: usize) -> bool {
        let nodes = visible(&self.incoming, &self.outgoing, &self.expanded);
        if nodes.is_empty() {
            return false;
        }
        let current = nodes
            .iter()
            .position(|n| Some(&n.node.id) == self.selected.as_ref())
            .unwrap_or(0);
        let next = match action {
            Action::Up => current.saturating_sub(count),
            Action::Down => current.saturating_add(count),
            Action::First => 0,
            Action::Last => nodes.len() - 1,
            Action::HalfUp => current.saturating_sub((self.scroll.visible() / 4).max(1)),
            Action::HalfDown => current.saturating_add((self.scroll.visible() / 4).max(1)),
            _ => return false,
        }
        .min(nodes.len() - 1);
        self.selected = Some(nodes[next].node.id.clone());
        self.follow = true;
        true
    }
}
impl<Id: Clone + Ord> Widget for Flow<Id> {
    type Settings = ();
    type Message = Id;
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.draw(frame, view);
    }
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            kind: Kind::List,
            mode: Mode::Normal,
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = vec![];
        for (key, action, label) in [
            (Key::char('j'), Action::Down, "Next node"),
            (Key::code(KeyCode::Down), Action::Down, "Next node"),
            (Key::char('k'), Action::Up, "Previous node"),
            (Key::code(KeyCode::Up), Action::Up, "Previous node"),
            (Key::char('G'), Action::Last, "Last node"),
            (Key::ctrl('d'), Action::HalfDown, "Page down"),
            (Key::ctrl('u'), Action::HalfUp, "Page up"),
            (Key::code(KeyCode::Enter), Action::Accept, "Open node"),
        ] {
            bindings.push(Binding::new(vec![key], action, label));
        }
        bindings.push(Binding::new(
            vec![Key::char('g'), Key::char('g')],
            Action::First,
            "First node",
        ));
        if self.selected.is_some() {
            bindings.extend([
                Binding::new(
                    vec![Key::code(KeyCode::Left)],
                    Action::Left,
                    "Collapse or parent node",
                )
                .command("collapse"),
                Binding::new(
                    vec![Key::code(KeyCode::Right)],
                    Action::Right,
                    "Expand or child node",
                )
                .command("expand"),
                Binding::new(
                    vec![Key::char(' ')],
                    Action::Custom("toggleFlow"),
                    "Toggle children",
                )
                .command("toggleChildren")
                .group(BindingGroup::Display),
            ]);
        }
        bindings
            .into_iter()
            .map(|b| b.pane(pane).command_scope(CommandScope::Pane))
            .collect()
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Id> {
        match event {
            Event::Action(action, count) if self.move_by(action, count) => Outcome::Handled,
            Event::Action(Action::Accept, _) => self
                .selected
                .clone()
                .map_or(Outcome::Ignored, Outcome::Message),
            Event::Action(
                action @ (Action::Left | Action::Right | Action::Custom("toggleFlow")),
                _,
            ) => {
                let Some(id) = self.selected.clone() else {
                    return Outcome::Ignored;
                };
                let expand = action == Action::Right
                    || action == Action::Custom("toggleFlow") && !self.is_expanded(&id);
                if self.set_expanded(&id, expand) {
                    return Outcome::Handled;
                }
                let nodes = path(&self.incoming, &id)
                    .or_else(|| path(&self.outgoing, &id))
                    .unwrap();
                let next = match action {
                    Action::Left => nodes
                        .len()
                        .checked_sub(2)
                        .and_then(|index| nodes.get(index))
                        .map(|n| n.id.clone()),
                    Action::Right => {
                        let node = nodes.last().unwrap();
                        node.children
                            .first()
                            .or_else(|| node.destinations().first())
                            .map(|n| n.id.clone())
                    }
                    _ => None,
                };
                if let Some(id) = next {
                    self.select(&id);
                }
                Outcome::Handled
            }
            Event::Mouse(mouse) => {
                let position = Position::new(mouse.column, mouse.row);
                if !self.area.contains(position) {
                    return Outcome::Ignored;
                }
                if let Some(delta) = crate::scroll::wheel_delta(mouse) {
                    self.follow = false;
                    return if self.scroll.scroll(delta) {
                        Outcome::Handled
                    } else {
                        Outcome::Ignored
                    };
                }
                if mouse.kind != MouseEventKind::Down(MouseButton::Left)
                    || !mouse.modifiers.is_empty()
                {
                    return Outcome::Ignored;
                }
                let caption = self.hits.iter().find(|hit| hit.row.contains(position));
                let Some(id) = caption
                    .map(|hit| &hit.id)
                    .or_else(|| self.ribbons.at(position))
                    .cloned()
                else {
                    return Outcome::Ignored;
                };
                let toggle = self.selected() == Some(&id)
                    || caption.is_some_and(|hit| hit.disclosure.contains(position));
                let leaf_caption = caption.is_some_and(|hit| hit.disclosure.is_empty());
                self.selected = Some(id.clone());
                if leaf_caption {
                    return Outcome::Message(id);
                }
                if toggle {
                    self.set_expanded(&id, !self.is_expanded(&id));
                }
                Outcome::Handled
            }
            _ => Outcome::Ignored,
        }
    }
    fn copy_text(&self) -> Option<String> {
        Some(
            self.selected
                .as_ref()
                .and_then(|id| path(&self.incoming, id).or_else(|| path(&self.outgoing, id)))
                .and_then(|nodes| nodes.last().map(|n| format!("{}\t{}", n.label, n.value)))
                .unwrap_or_default(),
        )
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        Some(
            self.hits
                .iter()
                .filter(|h| Some(&h.id) == self.selected.as_ref())
                .map(|h| h.text)
                .collect(),
        )
    }
}
