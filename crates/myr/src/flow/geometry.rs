use super::{Branch, Visible};
use std::collections::BTreeMap;

type Columns = BTreeMap<i32, Vec<usize>>;

/// All vertical coordinates are in terminal rows. A port is a continuous interval
/// along a node bar, shared by every column of its attached ribbon.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Port {
    pub top: f64,
    pub height: f64,
}
impl Port {
    pub fn middle(self) -> f64 {
        self.top + self.height / 2.0
    }
    fn slot(self) -> f64 {
        self.height.max(2.) + 1.
    }
}
#[derive(Clone, Copy)]
pub(super) struct Knot {
    pub port: Port,
    /// Vertical offset to the right-hand Bézier control, one third of a stage away.
    pub handle: f64,
}
impl From<Port> for Knot {
    fn from(port: Port) -> Self {
        Self { port, handle: 0. }
    }
}
#[derive(Default)]
pub(super) struct Station {
    pub stage: i32,
    pub port: Port,
    pub parent: Option<usize>,
    pub attachment: Port,
    /// Interval on this bar used by its link to the structural parent.
    pub link_port: Port,
    pub color: usize,
    pub via: Vec<(i32, Knot)>,
}
pub(super) struct Geometry {
    pub stations: Vec<Station>,
    pub height: usize,
    pub left: i32,
    pub right: i32,
}
fn align_branches(mut ids: &[usize], stations: &mut [Station], height: usize) {
    let mut remaining: f64 = ids.iter().map(|&i| stations[i].port.slot()).sum();
    let forks = ids
        .windows(2)
        .filter(|pair| stations[pair[0]].parent == stations[pair[1]].parent)
        .count();
    let fork_gap = ((height as f64 + 1. - remaining) / (forks + 1) as f64).clamp(0., 3.);
    remaining += fork_gap * forks as f64;
    let mut next = 0.0_f64;
    while let Some(&first) = ids.first() {
        let parent = stations[first].parent.unwrap();
        let count = ids
            .iter()
            .take_while(|&&i| stations[i].parent == Some(parent))
            .count();
        let (family, rest) = ids.split_at(count);
        let extent = family.iter().map(|&i| stations[i].port.slot()).sum::<f64>()
            + fork_gap * (family.len() - 1) as f64;
        let ideal = stations[parent].port.middle() - (extent - 1.) / 2.;
        let mut top = ideal.min(height as f64 - remaining + 1.).max(next);
        next = top + extent;
        for &i in family {
            let port = &mut stations[i].port;
            port.top = top + (port.height.max(2.) - port.height) / 2.;
            top += port.slot() + fork_gap;
        }
        remaining -= extent;
        ids = rest;
    }
}
#[derive(Clone, Copy)]
struct LayoutNode {
    parent: Option<usize>,
    stage: i32,
    branch: Branch,
    weight: Option<f64>,
    onward: Option<f64>,
    split: bool,
}

fn route_leaves(nodes: &[LayoutNode]) -> (Vec<LayoutNode>, Vec<usize>) {
    let left = nodes.iter().map(|n| n.stage).min().unwrap_or(-1).min(-1);
    let right = nodes.iter().map(|n| n.stage).max().unwrap_or(1).max(1);
    let mut leaf = vec![true; nodes.len()];
    for n in nodes {
        if let Some(p) = n.parent
            && n.branch == nodes[p].branch
        {
            leaf[p] = false;
        }
    }
    // Reserve a ribbon slot in each skipped column so long links pass beside
    // intervening bars and the pool. Only real nodes participate in interaction.
    let mut padded: Vec<LayoutNode> = Vec::with_capacity(nodes.len());
    let mut real: Vec<usize> = Vec::with_capacity(nodes.len());
    for (i, &node) in nodes.iter().enumerate() {
        let mut parent = node.parent.map(|p| real[p]);
        let parent_stage = parent.map_or(0, |p| padded[p].stage);
        let stage = if leaf[i] {
            if node.branch == Branch::Incoming {
                left
            } else {
                right
            }
        } else {
            node.stage
        };
        let step = (stage - parent_stage).signum();
        for distance in 1..(stage - parent_stage).abs() {
            padded.push(LayoutNode {
                parent,
                stage: parent_stage + distance * step,
                weight: node.onward,
                split: false,
                ..node
            });
            parent = Some(padded.len() - 1);
        }
        real.push(padded.len());
        padded.push(LayoutNode {
            parent,
            stage,
            ..node
        });
    }
    (padded, real)
}

impl Geometry {
    pub fn new<Id>(visible: &[Visible<'_, Id>], rows: usize, edge_leaves: bool) -> Self {
        let nodes: Vec<_> = visible
            .iter()
            .map(|v| LayoutNode {
                parent: v.parent,
                stage: v.stage,
                branch: v.branch,
                weight: v.node.weight,
                onward: v
                    .node
                    .split
                    .as_ref()
                    .map_or(v.node.weight, |s| s.onward_weight),
                split: v.node.split.is_some(),
            })
            .collect();
        if !edge_leaves {
            return Self::layout(&nodes, rows);
        }
        let (padded, real) = route_leaves(&nodes);
        let mut graph = Self::layout(&padded, rows);
        if padded.len() != nodes.len() {
            graph.join_routes(&nodes, &real);
        }
        graph
    }

    fn join_routes(&mut self, nodes: &[LayoutNode], real: &[usize]) {
        let hub = self.stations.len() - 1;
        let mut handles = vec![None; hub + 1];
        let mut routes = Vec::with_capacity(nodes.len());
        for (i, &index) in real.iter().enumerate() {
            let parent = nodes[i].parent.map_or(hub, |p| real[p]);
            let mut route = Vec::new();
            let mut last = index;
            while let Some(next) = self.stations[last].parent {
                if next == parent {
                    break;
                }
                route.push(next);
                last = next;
            }
            let attachment = self.stations[last].attachment;
            let station = &self.stations[index];
            let start = station.link_port.middle();
            let rise = attachment.middle() - start;
            let span = f64::from(self.stations[parent].stage - station.stage);
            for &j in &route {
                let waypoint = &self.stations[j];
                let t = f64::from(waypoint.stage - station.stage) / span;
                let top = start + rise * t * t * (3. - 2. * t) - waypoint.port.height / 2.;
                // Subdivide the full-span cubic without introducing a horizontal tangent.
                let handle = rise * 2. * t * (1. - t) / span;
                handles[j] = Some([top - handle, top + handle]);
            }
            routes.push((route, attachment));
        }
        self.constrain_curve_controls(&mut handles);
        let mut stations = Vec::with_capacity(nodes.len() + 1);
        for (i, (route, attachment)) in routes.into_iter().enumerate() {
            let mut station = std::mem::take(&mut self.stations[real[i]]);
            for j in route {
                let waypoint = &self.stations[j];
                let [left, right] = handles[j].unwrap();
                let port = Port {
                    top: (left + right) / 2.,
                    ..waypoint.port
                };
                station.via.push((
                    waypoint.stage,
                    Knot {
                        port,
                        handle: (right - left) / 2.,
                    },
                ));
            }
            station.attachment = attachment;
            station.parent = Some(nodes[i].parent.unwrap_or(nodes.len()));
            stations.push(station);
        }
        stations.push(self.stations.pop().unwrap());
        self.stations = stations;
    }

    // Keep both control columns in lane order. The cubic between ordered
    // controls stays between its neighbors, even when several ribbons bypass a bar.
    fn constrain_curve_controls(&self, handles: &mut [Option<[f64; 2]>]) {
        let mut columns = Columns::new();
        for (i, station) in self.stations.iter().enumerate() {
            columns.entry(station.stage).or_default().push(i);
        }
        let ports = |i: usize| self.stations[i].port;
        let gap = |above, below| {
            let upper = ports(above);
            (ports(below).top - upper.top - upper.height).clamp(0., 1.)
        };
        for ids in columns.values_mut() {
            ids.sort_by(|&a, &b| ports(a).top.total_cmp(&ports(b).top));
            for side in 0..2 {
                let mut bottom = self.height as f64;
                for (pos, &i) in ids.iter().enumerate().rev() {
                    let port = ports(i);
                    bottom = if let Some(h) = &mut handles[i] {
                        h[side] = h[side].min(bottom - port.height);
                        h[side]
                    } else {
                        port.top
                    };
                    if pos > 0 {
                        bottom -= gap(ids[pos - 1], i);
                    }
                }
                let mut top = 0.0;
                for (pos, &i) in ids.iter().enumerate() {
                    let port = ports(i);
                    if pos > 0 {
                        top += gap(ids[pos - 1], i);
                    }
                    top = if let Some(h) = &mut handles[i] {
                        h[side] = h[side].max(top);
                        h[side]
                    } else {
                        port.top
                    } + port.height;
                }
            }
        }
    }

    fn layout(nodes: &[LayoutNode], rows: usize) -> Self {
        let hub = nodes.len();
        let mut stations = Vec::<Station>::new();
        let mut root_index = 0;
        let mut columns = Columns::new();
        let mut side = Columns::new();
        let mut children = vec![Vec::new(); hub + 1];
        let maximum = nodes
            .iter()
            .flat_map(|v| [v.weight, v.onward])
            .flatten()
            .fold(0., f64::max);
        let normalized = |weight: Option<f64>| {
            if maximum > 0. {
                weight.unwrap_or(0.) / maximum
            } else {
                0.
            }
        };
        let mut weights = Vec::with_capacity(hub + 1);
        let mut onward = Vec::with_capacity(hub);
        for (i, item) in nodes.iter().enumerate() {
            let parent = item.parent.unwrap_or(hub);
            let stage = item.stage;
            let color = if parent == hub {
                root_index += 1;
                root_index - 1
            } else {
                stations[parent].color
            };
            let lane = if item.branch == Branch::Destination {
                &mut side
            } else {
                &mut columns
            };
            lane.entry(stage).or_default().push(i);
            children[parent].push(i);
            stations.push(Station {
                stage,
                parent: Some(parent),
                color,
                ..Default::default()
            });
            weights.push(normalized(item.weight));
            onward.push(normalized(item.onward));
        }
        let left = columns.keys().copied().min().unwrap_or(-1).min(-1);
        let right = columns
            .keys()
            .chain(side.keys())
            .copied()
            .max()
            .unwrap_or(1)
            .max(1);
        let total_at_pool = |branch| {
            children[hub]
                .iter()
                .copied()
                .filter(|&i| nodes[i].branch == branch)
                .map(|i| onward[i])
                .sum::<f64>()
        };
        weights.push(total_at_pool(Branch::Incoming).max(total_at_pool(Branch::Outgoing)));
        columns.insert(0, vec![hub]);
        stations.push(Station::default());
        let max_count = |lane: &Columns| lane.values().map(Vec::len).max().unwrap_or(0);
        let min_slots = (max_count(&columns) + max_count(&side)) * 3;
        let height = rows.max(min_slots + 1);
        // Leave two label rows and a separator for even the tiniest flows. Every
        // column then uses the same scale so equal amounts have equal thickness.
        let mut scale = f64::INFINITY;
        for ids in columns.values().chain(side.values()) {
            let sum: f64 = ids.iter().map(|&i| weights[i]).sum();
            if sum > 0. {
                let mut lo = 0.;
                let mut hi = height as f64 * 0.65 / sum;
                let budget = (height as f64 * 0.85).max(3. * ids.len() as f64);
                for _ in 0..28 {
                    let mid = (lo + hi) / 2.;
                    let used = ids
                        .iter()
                        .map(|&i| (weights[i] * mid).max(2.) + 1.)
                        .sum::<f64>();
                    if used <= budget {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                scale = scale.min(lo);
            }
        }
        if !scale.is_finite() {
            scale = 0.;
        }
        // A diversion may pass the pool's column without joining it. Reserve a
        // continuous lane above the trunk for its destinations and descendants.
        let mut side_height = 0;
        if !side.is_empty() {
            let extent = |lane: &Columns, scale: f64| {
                lane.values()
                    .map(|ids| {
                        ids.iter()
                            .map(|&i| (weights[i] * scale).max(2.) + 1.)
                            .sum::<f64>()
                    })
                    .fold(0., f64::max)
            };
            let budget = (height as f64 * 0.85).max(min_slots as f64);
            let mut lo = 0.;
            let mut hi = scale;
            for _ in 0..28 {
                let mid = (lo + hi) / 2.;
                if extent(&columns, mid) + extent(&side, mid) <= budget {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            scale = lo;
            side_height = extent(&side, scale).ceil() as usize;
        }
        let main_height = height - side_height;
        for (lane, available) in [(&columns, main_height), (&side, side_height)] {
            for ids in lane.values() {
                let used: f64 = ids.iter().map(|&i| (weights[i] * scale).max(2.)).sum();
                let gap = ((available as f64 - used) / (ids.len() + 1) as f64).max(0.);
                let mut y = gap;
                for &i in ids {
                    let h = weights[i] * scale;
                    let slot = h.max(2.);
                    stations[i].port = Port {
                        top: y + (slot - h) / 2.,
                        height: h,
                    };
                    y += slot + gap;
                }
            }
        }
        for depth in 2..=right.max(-left) {
            for stage in [-depth, depth] {
                if let Some(ids) = columns.get(&stage) {
                    align_branches(ids, &mut stations, main_height);
                }
            }
        }
        for &i in columns.values().flatten() {
            stations[i].port.top += side_height as f64;
        }
        for s in &mut stations {
            s.link_port = s.port;
        }
        for i in (0..hub).filter(|&i| nodes[i].split) {
            let destinations = children[i]
                .iter()
                .copied()
                .filter(|&j| nodes[j].branch == Branch::Destination);
            let bar = stations[i].port;
            let total = (destinations.clone().map(|j| weights[j]).sum::<f64>() + onward[i]) * scale;
            let mut top = bar.middle() - total.min(bar.height) / 2.;
            for j in destinations {
                let height = stations[j].port.height.min(bar.height);
                stations[j].attachment = Port { top, height };
                top += height;
            }
            stations[i].link_port = Port {
                top,
                height: (onward[i] * scale).min(bar.height),
            };
        }
        for (parent, family) in children.iter().enumerate() {
            for incoming in [true, false] {
                let ids: Vec<_> = family
                    .iter()
                    .copied()
                    .filter(|&i| (nodes[i].branch == Branch::Incoming) == incoming)
                    .filter(|&i| {
                        !(nodes[i].branch == Branch::Destination
                            && nodes.get(parent).is_some_and(|p| p.split))
                    })
                    .collect();
                let total: f64 = ids.iter().map(|&i| stations[i].link_port.height).sum();
                let p = stations[parent].port;
                let extent = total.min(p.height);
                let mut y = p.middle() - extent / 2.;
                for i in ids {
                    let h = if total > 0. {
                        extent * (stations[i].link_port.height / total)
                    } else {
                        0.
                    };
                    stations[i].attachment = Port { top: y, height: h };
                    y += h;
                }
            }
        }
        Self {
            stations,
            height,
            left,
            right,
        }
    }
}
