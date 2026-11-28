use super::{Error, GridSizing, Located, PaneCatalog, Track};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Size {
    pub width: u16,
    pub height: u16,
}
impl Size {
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Dimension {
    Cols,
    Rows,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Comparison {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Condition {
    Compare(Dimension, Comparison, u16),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
}
impl Condition {
    pub fn matches(&self, size: Size) -> bool {
        match self {
            Self::Compare(dimension, comparison, bound) => {
                let actual = match dimension {
                    Dimension::Cols => size.width,
                    Dimension::Rows => size.height,
                };
                match comparison {
                    Comparison::Less => actual < *bound,
                    Comparison::LessEqual => actual <= *bound,
                    Comparison::Greater => actual > *bound,
                    Comparison::GreaterEqual => actual >= *bound,
                }
            }
            Self::And(a, b) => a.matches(size) && b.matches(size),
            Self::Or(a, b) => a.matches(size) || b.matches(size),
        }
    }
}
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GridSpec {
    pub cells: Vec<Vec<Located<String>>>,
    pub sizing: Option<Located<GridSizing>>,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub groups: Vec<GroupSpec>,
}
/// A layout-only child, referenced by name in its containing grid.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GroupSpec {
    pub name: Located<String>,
    pub layout: LayoutSpec,
}
impl GroupSpec {
    pub fn new(name: impl Into<String>, layout: LayoutSpec) -> Self {
        Self {
            name: name.into().into(),
            layout,
        }
    }
}
impl GridSpec {
    pub fn with_group(mut self, group: GroupSpec) -> Self {
        self.groups.push(group);
        self
    }
    pub fn rows(rows: &[&[&str]]) -> Self {
        Self {
            cells: rows
                .iter()
                .map(|row| row.iter().map(|name| name.to_string().into()).collect())
                .collect(),
            sizing: None,
            groups: vec![],
        }
    }
}
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LayoutSpec {
    pub default: Located<GridSpec>,
    pub variants: Vec<(Located<Condition>, Located<GridSpec>)>,
}
impl LayoutSpec {
    pub fn is_nested(&self) -> bool {
        std::iter::once(&self.default)
            .chain(self.variants.iter().map(|(_, g)| g))
            .any(|g| !g.value.groups.is_empty())
    }
    pub fn new(grid: GridSpec) -> Self {
        Self {
            default: grid.into(),
            variants: vec![],
        }
    }
}
#[derive(Clone, Debug)]
pub struct Region {
    pub pane: String,
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub minimum: Size,
}
#[derive(Clone, Debug)]
pub struct Group {
    pub name: Located<String>,
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub layout: Layout,
}
#[derive(Clone, Copy, Debug)]
pub enum GridNode<'a> {
    Pane(&'a Region),
    Group(&'a Group),
}
#[derive(Clone, Debug)]
enum NodeIndex {
    Pane(usize),
    Group(usize),
}
#[derive(Clone, Debug)]
pub struct Grid {
    columns: usize,
    rows: usize,
    regions: Vec<Region>,
    groups: Vec<Group>,
    order: Vec<NodeIndex>,
    panes: Vec<Located<String>>,
    column_tracks: Vec<Track>,
    row_tracks: Vec<Track>,
    column_gap: u16,
    row_gap: u16,
}
#[derive(Clone, Debug)]
pub struct Layout {
    default: Grid,
    variants: Vec<(Condition, Grid)>,
    panes: Vec<Located<String>>,
}
impl Grid {
    fn validate(
        spec: &Located<GridSpec>,
        catalog: &PaneCatalog,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<Self, Error> {
        let mut definitions = BTreeMap::new();
        for group in &spec.value.groups {
            super::valid_name(&group.name)?;
            if catalog.get(&group.name.value).is_some() {
                return Err(Error::new(
                    &group.name.source,
                    "A group name must not shadow a pane name",
                ));
            }
            if let Some(previous) = definitions.insert(group.name.value.as_str(), group) {
                return Err(Error::new(&group.name.source, "Duplicate group name")
                    .related(&previous.name.source));
            }
        }
        let rows = &spec.value.cells;
        let columns = rows.first().map_or(0, Vec::len);
        if columns == 0 || rows.len() > u16::MAX as usize || columns > u16::MAX as usize {
            return Err(Error::new(
                &spec.source,
                "A layout needs a nonempty, terminal-sized grid",
            ));
        }
        if rows.iter().any(|row| row.len() != columns) {
            return Err(Error::new(
                &spec.source,
                "Grid rows must have equal column counts",
            ));
        }
        budget.cells = budget
            .cells
            .saturating_add(rows.len().saturating_mul(columns));
        if budget.cells > MAX_LAYOUT_CELLS {
            return Err(Error::new(
                &spec.source,
                "Layout exceeds 65536 cells across groups and variants",
            ));
        }
        let sizing = spec
            .value
            .sizing
            .as_ref()
            .map(|s| s.value.clone())
            .unwrap_or_default();
        let (column_tracks, column_gap) = sizing.columns(columns, &spec.source)?;
        let (row_tracks, row_gap) = sizing.rows(rows.len(), &spec.source)?;
        let mut bounds: BTreeMap<&str, (usize, usize, usize, usize, usize)> = BTreeMap::new();
        let mut order = vec![];
        for (y, row) in rows.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                if cell.value == "empty" {
                    continue;
                }
                if catalog.get(&cell.value).is_none()
                    && !definitions.contains_key(cell.value.as_str())
                {
                    return Err(Error::new(
                        &cell.source,
                        format!(
                            "Unknown {} {:?}",
                            if definitions.is_empty() {
                                "pane"
                            } else {
                                "pane or group"
                            },
                            cell.value
                        ),
                    ));
                }
                let name = cell.value.as_str();
                if !bounds.contains_key(name) {
                    order.push(cell);
                }
                let b = bounds.entry(name).or_insert((x, y, x, y, 0));
                b.0 = b.0.min(x);
                b.1 = b.1.min(y);
                b.2 = b.2.max(x);
                b.3 = b.3.max(y);
                b.4 += 1;
            }
        }
        if order.is_empty() {
            return Err(Error::new(&spec.source, "A screen needs at least one pane"));
        }
        for group in definitions.values() {
            if !bounds.contains_key(group.name.value.as_str()) {
                return Err(Error::new(
                    &group.name.source,
                    "Group is not placed in its containing grid",
                ));
            }
        }
        budget.nodes = budget.nodes.saturating_add(order.len());
        if budget.nodes > MAX_LAYOUT_NODES {
            return Err(Error::new(
                &spec.source,
                "Layout exceeds 4096 nodes across groups and variants",
            ));
        }
        let mut regions = vec![];
        let mut groups = vec![];
        let mut node_order = vec![];
        let mut panes: Vec<Located<String>> = vec![];
        let mut seen = BTreeMap::new();
        for cell in order {
            let (x, y, right, bottom, count) = bounds[cell.value.as_str()];
            let (width, height) = (right - x + 1, bottom - y + 1);
            if width * height != count {
                return Err(Error::new(
                    &cell.source,
                    format!("Pane {:?} must occupy one rectangle", cell.value),
                ));
            }
            let leaves = if let Some(group) = definitions.get(cell.value.as_str()) {
                let layout = Layout::validate_at(&group.layout, catalog, depth + 1, budget)
                    .map_err(|mut error| {
                        error.message = format!("{}: {}", group.name.value, error.message);
                        error.related(&group.name.source)
                    })?;
                let leaves = layout.panes.clone();
                node_order.push(NodeIndex::Group(groups.len()));
                groups.push(Group {
                    name: group.name.clone(),
                    x,
                    y,
                    width,
                    height,
                    layout,
                });
                leaves
            } else {
                let pane = catalog.get(&cell.value).unwrap();
                node_order.push(NodeIndex::Pane(regions.len()));
                regions.push(Region {
                    pane: pane.name.value.clone(),
                    x,
                    y,
                    width,
                    height,
                    minimum: pane.minimum,
                });
                vec![cell.clone()]
            };
            for leaf in leaves {
                if let Some(previous) = seen.insert(leaf.value.clone(), leaf.source.clone()) {
                    return Err(Error::new(&leaf.source, format!("Pane {:?} belongs to multiple sibling regions; place its alternatives in one layout's variants", leaf.value)).related(&previous));
                }
                panes.push(leaf);
            }
        }
        Ok(Self {
            columns,
            rows: rows.len(),
            regions,
            groups,
            order: node_order,
            panes,
            column_tracks,
            row_tracks,
            column_gap,
            row_gap,
        })
    }
    pub fn column_tracks(&self) -> &[Track] {
        &self.column_tracks
    }
    pub fn row_tracks(&self) -> &[Track] {
        &self.row_tracks
    }
    pub fn column_gap(&self) -> u16 {
        self.column_gap
    }
    pub fn row_gap(&self) -> u16 {
        self.row_gap
    }
    pub fn columns(&self) -> usize {
        self.columns
    }
    pub fn rows(&self) -> usize {
        self.rows
    }
    /// Ordered direct children. Groups are not panes; recurse into their layouts.
    pub fn nodes(&self) -> impl Iterator<Item = GridNode<'_>> {
        self.order.iter().map(|index| match *index {
            NodeIndex::Pane(i) => GridNode::Pane(&self.regions[i]),
            NodeIndex::Group(i) => GridNode::Group(&self.groups[i]),
        })
    }
    /// Direct pane regions only; use `nodes` for grids containing groups.
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
}
pub const MAX_LAYOUT_DEPTH: usize = 16;
pub const MAX_LAYOUT_NODES: usize = 4096;
pub const MAX_LAYOUT_CELLS: usize = 65536;
#[derive(Default)]
struct Budget {
    nodes: usize,
    cells: usize,
}
impl Layout {
    pub fn validate(spec: &LayoutSpec, catalog: &PaneCatalog) -> Result<Self, Error> {
        Self::validate_at(spec, catalog, 0, &mut Budget::default())
    }
    fn validate_at(
        spec: &LayoutSpec,
        catalog: &PaneCatalog,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<Self, Error> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(Error::new(
                &spec.default.source,
                "Layout nesting exceeds 16 groups",
            ));
        }
        let default = Grid::validate(&spec.default, catalog, depth, budget)?;
        let variants = spec
            .variants
            .iter()
            .map(|(condition, grid)| {
                Ok((
                    condition.value.clone(),
                    Grid::validate(grid, catalog, depth, budget)?,
                ))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let mut seen = BTreeSet::new();
        let panes = std::iter::once(&default)
            .chain(variants.iter().map(|(_, g)| g))
            .flat_map(|g| &g.panes)
            .filter(|p| seen.insert(p.value.clone()))
            .cloned()
            .collect();
        Ok(Self {
            default,
            variants,
            panes,
        })
    }
    /// Leaf membership across all variants, in first-appearance depth-first order.
    pub fn panes(&self) -> &[Located<String>] {
        &self.panes
    }
    pub fn default_grid(&self) -> &Grid {
        &self.default
    }
    pub fn variants(&self) -> &[(Condition, Grid)] {
        &self.variants
    }
}
