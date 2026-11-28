use super::PaneCatalog;
use crate::focus::{Focus, PaneId, Target};
pub use myr_layout::{
    Comparison, Condition, Dimension, GridSizing, GridSpec, GroupSpec, LayoutSpec, Track,
};
use ratatui::layout::{Rect, Size};

#[derive(Clone, Debug)]
struct Region {
    content: Content,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}
#[derive(Clone, Debug)]
enum Content {
    Pane {
        target: Target,
        minimum: Size,
    },
    Group {
        name: myr_layout::Located<String>,
        layout: Box<Layout>,
    },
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
                .nodes()
                .map(|node| match node {
                    myr_layout::GridNode::Pane(region) => {
                        let pane = catalog.get(&region.pane).expect("Validated pane catalog");
                        Region {
                            content: Content::Pane {
                                target: Target::new(pane.id, pane.kind),
                                minimum: pane.minimum,
                            },
                            x: region.x,
                            y: region.y,
                            width: region.width,
                            height: region.height,
                        }
                    }
                    myr_layout::GridNode::Group(group) => Region {
                        content: Content::Group {
                            name: group.name.clone(),
                            layout: Box::new(Layout::bind(&group.layout, &[], catalog)),
                        },
                        x: group.x,
                        y: group.y,
                        width: group.width,
                        height: group.height,
                    },
                })
                .collect(),
        }
    }
    /// All leaf members, including alternatives inside child groups.
    pub fn panes(&self) -> impl Iterator<Item = Target> + '_ {
        self.regions
            .iter()
            .flat_map(|region| match &region.content {
                Content::Pane { target, .. } => vec![*target],
                Content::Group { layout, .. } => layout.panes(),
            })
    }
    fn selected_panes(&self, size: Size) -> Vec<Target> {
        let columns = allocate(&self.columns, self.column_gap, size.width);
        let rows = allocate(&self.rows, self.row_gap, size.height);
        self.regions
            .iter()
            .flat_map(|region| match &region.content {
                Content::Pane { target, .. } => vec![*target],
                Content::Group { layout, .. } => {
                    let size = Size::new(
                        columns[region.x + region.width - 1].end - columns[region.x].start,
                        rows[region.y + region.height - 1].end - rows[region.y].start,
                    );
                    layout.select(size).selected_panes(size)
                }
            })
            .collect()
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
        let mut targets = Vec::new();
        for region in &self.regions {
            let rect = Rect::new(
                area.x + columns[region.x].start,
                area.y + rows[region.y].start,
                columns[region.x + region.width - 1].end - columns[region.x].start,
                rows[region.y + region.height - 1].end - rows[region.y].start,
            );
            match &region.content {
                Content::Pane { target, minimum } => {
                    if rect.width < minimum.width || rect.height < minimum.height {
                        return Err(ArrangeError::Pane(TooSmall {
                            pane: target.id,
                            minimum: *minimum,
                            available: rect.as_size(),
                        }));
                    }
                    targets.push(Target {
                        area: rect,
                        ..*target
                    });
                }
                Content::Group { name, layout } => {
                    targets.extend(
                        layout
                            .select(rect.as_size())
                            .targets(rect)
                            .map_err(|error| error.in_group(name, rect))?,
                    );
                }
            }
        }
        Ok(targets)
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
            for target in grid.panes() {
                if !targets.iter().any(|t: &Target| t.id == target.id) {
                    targets.push(target);
                }
            }
        }
        targets.extend(self.floating());
        targets
    }
    /// Includes panes used by any grid variant and explicitly configured screen floats.
    pub fn availability(&self, terminal: Size) -> Vec<PaneAvailability> {
        self.availability_in(terminal, Rect::new(0, 0, terminal.width, terminal.height))
    }
    /// Child variants use the actual content rectangle, which may exclude screen chrome.
    /// Membership ignores leaf minima; if fixed tracks do not fit, flex tracks get zero cells.
    pub fn availability_in(&self, terminal: Size, area: Rect) -> Vec<PaneAvailability> {
        let selected = self.select(terminal).selected_panes(area.as_size());
        self.panes()
            .into_iter()
            .map(|target| PaneAvailability {
                in_grid: selected.iter().any(|visible| visible.id == target.id),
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
    Grid {
        minimum: Size,
        available: Size,
    },
    Pane(TooSmall),
    Group {
        path: Vec<String>,
        source: myr_layout::Source,
        area: Rect,
        cause: Box<ArrangeError>,
    },
}
impl ArrangeError {
    fn in_group(self, name: &myr_layout::Located<String>, area: Rect) -> Self {
        if let Self::Group {
            mut path,
            source,
            area,
            cause,
        } = self
        {
            path.insert(0, name.value.clone());
            Self::Group {
                path,
                source,
                area,
                cause,
            }
        } else {
            Self::Group {
                path: vec![name.value.clone()],
                source: name.source.clone(),
                area,
                cause: Box::new(self),
            }
        }
    }
}
impl std::fmt::Display for ArrangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pane(error) => error.fmt(f),
            Self::Group { path, cause, .. } => write!(f, "root/{}: {cause}", path.join("/")),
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
    // Membership selection still works when geometry cannot fit; actual arrangement
    // rejects insufficient track space before calling this allocator.
    let remaining = u64::from(available.saturating_sub(axis_minimum(tracks, gap)));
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
