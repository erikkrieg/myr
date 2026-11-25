use super::PaneCatalog;
use crate::focus::{Focus, PaneId, Target};
pub use myr_layout::{Comparison, Condition, Dimension, GridSpec, LayoutSpec};
use ratatui::layout::{Rect, Size};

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
    fn bind(grid: &myr_layout::Grid, catalog: &PaneCatalog) -> Self {
        Self {
            columns: grid.columns(),
            rows: grid.rows(),
            regions: grid
                .regions()
                .iter()
                .map(|region| {
                    let pane = catalog.get(&region.pane).expect("Validated pane catalog");
                    Region {
                        target: Target::new(pane.id, pane.kind),
                        x: region.x,
                        y: region.y,
                        width: region.width,
                        height: region.height,
                        minimum: pane.minimum,
                    }
                })
                .collect(),
        }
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
    pub(super) fn bind(layout: &myr_layout::Layout, catalog: &PaneCatalog) -> Self {
        Self {
            default: Grid::bind(layout.default_grid(), catalog),
            variants: layout
                .variants()
                .iter()
                .map(|(condition, grid)| (condition.clone(), Grid::bind(grid, catalog)))
                .collect(),
        }
    }
    /// Conditions use the full terminal size; geometry uses the host's content area.
    pub fn select(&self, terminal: Size) -> &Grid {
        self.variants
            .iter()
            .find(|(condition, _)| {
                condition.matches(myr_layout::Size::new(terminal.width, terminal.height))
            })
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
