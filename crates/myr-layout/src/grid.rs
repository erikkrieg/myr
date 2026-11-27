use super::{Error, GridSizing, Located, PaneCatalog, Track};
use std::collections::BTreeMap;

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
}
impl GridSpec {
    pub fn rows(rows: &[&[&str]]) -> Self {
        Self {
            cells: rows
                .iter()
                .map(|row| row.iter().map(|name| name.to_string().into()).collect())
                .collect(),
            sizing: None,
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
pub struct Grid {
    columns: usize,
    rows: usize,
    regions: Vec<Region>,
    column_tracks: Vec<Track>,
    row_tracks: Vec<Track>,
    column_gap: u16,
    row_gap: u16,
}
#[derive(Clone, Debug)]
pub struct Layout {
    default: Grid,
    variants: Vec<(Condition, Grid)>,
}
impl Grid {
    fn validate(spec: &Located<GridSpec>, catalog: &PaneCatalog) -> Result<Self, Error> {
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
                if catalog.get(&cell.value).is_none() {
                    return Err(Error::new(
                        &cell.source,
                        format!("Unknown pane {:?}", cell.value),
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
        let mut regions = vec![];
        for cell in order {
            let (x, y, right, bottom, count) = bounds[cell.value.as_str()];
            let (width, height) = (right - x + 1, bottom - y + 1);
            if width * height != count {
                return Err(Error::new(
                    &cell.source,
                    format!("Pane {:?} must occupy one rectangle", cell.value),
                ));
            }
            let pane = catalog.get(&cell.value).unwrap();
            regions.push(Region {
                pane: pane.name.value.clone(),
                x,
                y,
                width,
                height,
                minimum: pane.minimum,
            });
        }
        Ok(Self {
            columns,
            rows: rows.len(),
            regions,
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
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
}
impl Layout {
    pub fn validate(spec: &LayoutSpec, catalog: &PaneCatalog) -> Result<Self, Error> {
        Ok(Self {
            default: Grid::validate(&spec.default, catalog)?,
            variants: spec
                .variants
                .iter()
                .map(|(condition, grid)| {
                    Ok((condition.value.clone(), Grid::validate(grid, catalog)?))
                })
                .collect::<Result<_, Error>>()?,
        })
    }
    pub fn default_grid(&self) -> &Grid {
        &self.default
    }
    pub fn variants(&self) -> &[(Condition, Grid)] {
        &self.variants
    }
}
