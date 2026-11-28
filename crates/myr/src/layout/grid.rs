use super::PaneCatalog;
use crate::focus::{Focus, PaneId, Target};
pub use myr_layout::{Comparison, Condition, Dimension, GridSizing, GridSpec, LayoutSpec, Track};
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
    columns: Vec<Track>,
    rows: Vec<Track>,
    column_gap: u16,
    row_gap: u16,
    regions: Vec<Region>,
}
/// Membership in the selected grid, independent of whether geometry fits the terminal.
#[derive(Clone, Copy, Debug)]
pub struct PaneAvailability {
    pub target: Target,
    pub in_grid: bool,
}
#[derive(Clone, Debug)]
pub struct Layout {
    default: Grid,
    variants: Vec<(Condition, Grid)>,
    floating: Vec<Target>,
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
            columns: grid.column_tracks().to_vec(),
            rows: grid.row_tracks().to_vec(),
            column_gap: grid.column_gap(),
            row_gap: grid.row_gap(),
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
    pub fn panes(&self) -> impl Iterator<Item = Target> + '_ {
        self.regions.iter().map(|region| region.target)
    }
    pub fn targets(&self, area: Rect) -> Result<Vec<Target>, ArrangeError> {
        let required = Size::new(
            axis_minimum(&self.columns, self.column_gap),
            axis_minimum(&self.rows, self.row_gap),
        );
        if required.width > area.width || required.height > area.height {
            return Err(ArrangeError::Grid {
                minimum: required,
                available: area.as_size(),
            });
        }
        let columns = allocate(&self.columns, self.column_gap, area.width);
        let rows = allocate(&self.rows, self.row_gap, area.height);
        self.regions
            .iter()
            .map(|region| {
                let rect = Rect::new(
                    area.x + columns[region.x].start,
                    area.y + rows[region.y].start,
                    columns[region.x + region.width - 1].end - columns[region.x].start,
                    rows[region.y + region.height - 1].end - rows[region.y].start,
                );
                if rect.width < region.minimum.width || rect.height < region.minimum.height {
                    return Err(ArrangeError::Pane(TooSmall {
                        pane: region.target.id,
                        minimum: region.minimum,
                        available: rect.as_size(),
                    }));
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
    pub(super) fn bind(
        layout: &myr_layout::Layout,
        floating: &[String],
        catalog: &PaneCatalog,
    ) -> Self {
        Self {
            default: Grid::bind(layout.default_grid(), catalog),
            floating: floating
                .iter()
                .map(|name| {
                    let pane = catalog.get(name).expect("Validated floating pane");
                    Target::new(pane.id, pane.kind)
                })
                .collect(),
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
    /// Optional screen floats start closed; the host opens them in response to an action.
    pub fn floating(&self) -> impl Iterator<Item = Target> + '_ {
        self.floating.iter().copied()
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
        targets.extend(self.floating());
        targets
    }
    /// Includes panes used by any grid variant and explicitly configured screen floats.
    pub fn availability(&self, terminal: Size) -> Vec<PaneAvailability> {
        let grid = self.select(terminal);
        self.panes()
            .into_iter()
            .map(|target| PaneAvailability {
                in_grid: grid.panes().any(|visible| visible.id == target.id),
                target,
            })
            .collect()
    }
    /// Update visibility without destroying hidden panes' application-owned state.
    pub fn arrange(
        &self,
        terminal: Size,
        area: Rect,
        focus: &mut Focus,
    ) -> Result<Vec<Target>, ArrangeError> {
        focus.clear_areas();
        let targets = self.select(terminal).targets(area)?;
        for target in &targets {
            focus.set_area(target.id, target.area);
        }
        focus.ensure_visible();
        Ok(targets)
    }
}

/// Geometry can fail before a pane is allocated, or at a pane's declared minimum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrangeError {
    Grid { minimum: Size, available: Size },
    Pane(TooSmall),
}
impl std::fmt::Display for ArrangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pane(error) => error.fmt(f),
            Self::Grid { minimum, available } => write!(
                f,
                "Fixed grid tracks and gaps need at least {}×{} cells (has {}×{}).",
                minimum.width, minimum.height, available.width, available.height
            ),
        }
    }
}
impl std::error::Error for ArrangeError {}
fn axis_minimum(tracks: &[Track], gap: u16) -> u16 {
    let fixed: u32 = tracks
        .iter()
        .map(|t| match t {
            Track::Fixed(n) => u32::from(*n),
            _ => 0,
        })
        .sum();
    // Model validation bounds fixed sizes plus gaps to the terminal coordinate range.
    (fixed + u32::from(gap) * tracks.len().saturating_sub(1) as u32) as u16
}
fn allocate(tracks: &[Track], gap: u16, available: u16) -> Vec<std::ops::Range<u16>> {
    let remaining = u64::from(available - axis_minimum(tracks, gap));
    let weights: u64 = tracks
        .iter()
        .map(|t| match t {
            Track::Flex(n) => u64::from(*n),
            _ => 0,
        })
        .sum();
    let mut weight = 0;
    let mut offset = 0;
    tracks
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let length = match track {
                Track::Fixed(n) => *n,
                Track::Flex(n) => {
                    let before = remaining * weight / weights;
                    weight += u64::from(*n);
                    (remaining * weight / weights - before) as u16
                }
            };
            let range = offset..offset + length;
            offset += length;
            if index + 1 < tracks.len() {
                offset += gap;
            }
            range
        })
        .collect()
}
