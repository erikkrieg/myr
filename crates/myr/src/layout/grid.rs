use super::{Error, Located, PaneCatalog};
use crate::focus::{Focus, PaneId, Target};
use ratatui::layout::{Rect, Size};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    Cols,
    Rows,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}
#[derive(Clone, Debug, PartialEq, Eq)]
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
pub struct GridSpec(pub Vec<Vec<Located<String>>>);
impl GridSpec {
    pub fn rows(rows: &[&[&str]]) -> Self {
        Self(
            rows.iter()
                .map(|row| row.iter().map(|name| name.to_string().into()).collect())
                .collect(),
        )
    }
}
#[derive(Clone, Debug)]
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
struct Region {
    target: Target,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    minimum: Size,
}
#[derive(Clone, Debug)]
pub struct Grid {
    columns: usize,
    rows: usize,
    regions: Vec<Region>,
}
#[derive(Clone, Debug)]
pub struct Layout {
    default: Grid,
    variants: Vec<(Condition, Grid)>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooSmall {
    pub pane: PaneId,
    pub minimum: Size,
    pub available: Size,
}
impl std::fmt::Display for TooSmall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Widen or heighten this screen: {} needs {}×{} cells (has {}×{}).",
            self.pane.0,
            self.minimum.width,
            self.minimum.height,
            self.available.width,
            self.available.height
        )
    }
}
impl std::error::Error for TooSmall {}
impl Grid {
    fn validate(spec: &Located<GridSpec>, catalog: &PaneCatalog) -> Result<Self, Error> {
        let rows = &spec.value.0;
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
                target: Target::new(pane.id, pane.kind),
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
    pub fn targets(&self, area: Rect) -> Result<Vec<Target>, TooSmall> {
        let x = |cell: usize| {
            area.x + (u32::from(area.width) * cell as u32 / self.columns as u32) as u16
        };
        let y =
            |cell: usize| area.y + (u32::from(area.height) * cell as u32 / self.rows as u32) as u16;
        self.regions
            .iter()
            .map(|region| {
                let rect = Rect::new(
                    x(region.x),
                    y(region.y),
                    x(region.x + region.width) - x(region.x),
                    y(region.y + region.height) - y(region.y),
                );
                if rect.width < region.minimum.width || rect.height < region.minimum.height {
                    return Err(TooSmall {
                        pane: region.target.id,
                        minimum: region.minimum,
                        available: rect.as_size(),
                    });
                }
                Ok(Target {
                    area: rect,
                    ..region.target
                })
            })
            .collect()
    }
}
impl Layout {
    pub(crate) fn validate(spec: &LayoutSpec, catalog: &PaneCatalog) -> Result<Self, Error> {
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
    /// Conditions use the full terminal size; geometry uses the host's content area.
    pub fn select(&self, terminal: Size) -> &Grid {
        self.variants
            .iter()
            .find(|(condition, _)| condition.matches(terminal))
            .map_or(&self.default, |(_, grid)| grid)
    }
    pub fn panes(&self) -> Vec<Target> {
        let mut targets = vec![];
        for grid in std::iter::once(&self.default).chain(self.variants.iter().map(|(_, g)| g)) {
            for region in &grid.regions {
                if !targets.iter().any(|t: &Target| t.id == region.target.id) {
                    targets.push(region.target);
                }
            }
        }
        targets
    }
    /// Update visibility without destroying hidden panes' application-owned state.
    pub fn arrange(
        &self,
        terminal: Size,
        area: Rect,
        focus: &mut Focus,
    ) -> Result<Vec<Target>, TooSmall> {
        focus.clear_areas();
        let targets = self.select(terminal).targets(area)?;
        for target in &targets {
            focus.set_area(target.id, target.area);
        }
        focus.ensure_visible();
        Ok(targets)
    }
}
