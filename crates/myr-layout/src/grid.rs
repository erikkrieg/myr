use super::{Error, Located, PaneCatalog};
use std::collections::BTreeMap;

/// Dimensions of a terminal or pane in terminal cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Size {
    /// Number of terminal columns.
    pub width: u16,
    /// Number of terminal rows.
    pub height: u16,
}
impl Size {
    /// Creates a size from a column count followed by a row count.
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }
}
/// Terminal axis to measure in a layout condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Dimension {
    /// Full terminal width in columns (`cols`).
    Cols,
    /// Full terminal height in rows (`rows`).
    Rows,
}
/// Comparison between a terminal dimension and a threshold in cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Comparison {
    /// Strictly below the threshold (`<`).
    Less,
    /// At or below the threshold (`<=`).
    LessEqual,
    /// Strictly above the threshold (`>`).
    Greater,
    /// At or above the threshold (`>=`).
    GreaterEqual,
}
/// A terminal size test for selecting a grid.
///
/// In `.myr`, `&&` binds more tightly than `||`. Parentheses override that order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Condition {
    /// Tests a dimension against a cell count, as in `cols < 80`.
    Compare(Dimension, Comparison, u16),
    /// Matches when both conditions hold (`&&`).
    And(Box<Self>, Box<Self>),
    /// Matches when either or both conditions hold (`||`).
    Or(Box<Self>, Box<Self>),
}
impl Condition {
    /// Tests the condition against `size`. Pass the full terminal size before reserving
    /// space for headers or other controls.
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
/// A proposed grid of equal cells. Repeat a pane name to span one solid rectangle.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct GridSpec {
    /// Pane names in rows from top to bottom and columns from left to right.
    /// Use `empty` to reserve a blank cell.
    pub cells: Vec<Vec<Located<String>>>,
}
impl GridSpec {
    /// Copies the names into an owned grid. `Layout::validate` checks the shape and pane names.
    pub fn rows(rows: &[&[&str]]) -> Self {
        Self {
            cells: rows
                .iter()
                .map(|row| row.iter().map(|name| name.to_string().into()).collect())
                .collect(),
        }
    }
}
/// A screen's default grid and its alternatives for different terminal sizes.
/// A user layout replaces the entire specification, including all variants.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LayoutSpec {
    /// Grid to use when no condition matches.
    pub default: Located<GridSpec>,
    /// Complete grids in priority order. The first matching condition wins.
    pub variants: Vec<(Located<Condition>, Located<GridSpec>)>,
}
impl LayoutSpec {
    /// Takes `grid` as the default and starts with no conditional variants.
    pub fn new(grid: GridSpec) -> Self {
        Self {
            default: grid.into(),
            variants: vec![],
        }
    }
}
/// One pane's rectangular span in grid coordinates, measured from the top left.
#[derive(Clone, Debug)]
pub struct Region {
    /// Registered name of the pane occupying this rectangle.
    pub pane: String,
    /// Zero-based index of the leftmost grid column.
    pub x: usize,
    /// Zero-based index of the top grid row.
    pub y: usize,
    /// Number of grid columns spanned.
    pub width: usize,
    /// Number of grid rows spanned.
    pub height: usize,
    /// Minimum outer size in terminal cells, including the pane's border and padding.
    pub minimum: Size,
}
/// A validated grid with one rectangular region per pane it contains.
#[derive(Clone, Debug)]
pub struct Grid {
    columns: usize,
    rows: usize,
    regions: Vec<Region>,
}
/// A screen layout whose default grid and all variants have passed catalog validation.
#[derive(Clone, Debug)]
pub struct Layout {
    default: Grid,
    variants: Vec<(Condition, Grid)>,
}
impl Grid {
    /// Check dimensions and rectangular spans without requiring registered pane names.
    pub fn validate_shape(spec: &Located<GridSpec>) -> Result<(), Error> {
        Self::validate(spec, None).map(drop)
    }

    fn validate(spec: &Located<GridSpec>, catalog: Option<&PaneCatalog>) -> Result<Self, Error> {
        let rows = &spec.value.cells;
        let columns = rows.first().map_or(0, Vec::len);
        if columns == 0 || rows.len() > u16::MAX as usize || columns > u16::MAX as usize {
            return Err(Error::new(
                &spec.source,
                "A layout needs a nonempty, terminal-sized grid",
            ));
        }
        if let Some(row) = rows.iter().find(|row| row.len() != columns) {
            let cell = row.get(columns).or_else(|| row.last());
            return Err(Error::new(
                cell.map_or(&spec.source, |cell| &cell.source),
                "Grid rows must have equal column counts",
            ));
        }
        let mut bounds: BTreeMap<&str, (usize, usize, usize, usize, usize)> = BTreeMap::new();
        let mut order = vec![];
        for (y, row) in rows.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                if cell.value == "empty" {
                    continue;
                }
                if catalog.is_some_and(|catalog| catalog.get(&cell.value).is_none()) {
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
            let Some(catalog) = catalog else { continue };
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
        })
    }
    /// Returns the grid's column count, including columns filled with `empty`.
    pub fn columns(&self) -> usize {
        self.columns
    }
    /// Returns the grid's row count, including rows filled with `empty`.
    pub fn rows(&self) -> usize {
        self.rows
    }
    /// Borrows pane regions in order of first appearance, scanning each row from left to right.
    /// Cells marked `empty` have no region.
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
}
impl Layout {
    /// Builds an owned layout by checking the default grid and every variant against `catalog`.
    ///
    /// Each grid needs at least one pane, equal row lengths and dimensions that fit in `u16`.
    /// Each pane must be registered and fill one rectangle. The first violation returns an
    /// error at its source. The runtime checks pane minimum sizes when arranging the grid.
    pub fn validate(spec: &LayoutSpec, catalog: &PaneCatalog) -> Result<Self, Error> {
        Ok(Self {
            default: Grid::validate(&spec.default, Some(catalog))?,
            variants: spec
                .variants
                .iter()
                .map(|(condition, grid)| {
                    Ok((
                        condition.value.clone(),
                        Grid::validate(grid, Some(catalog))?,
                    ))
                })
                .collect::<Result<_, Error>>()?,
        })
    }
    /// Borrows the fallback grid used when no variant matches the terminal size.
    pub fn default_grid(&self) -> &Grid {
        &self.default
    }
    /// Borrows the alternatives in declaration order. The runtime uses the first matching grid.
    pub fn variants(&self) -> &[(Condition, Grid)] {
        &self.variants
    }
}
