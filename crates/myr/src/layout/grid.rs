use super::{PaneCatalog, PaneSettings};
use crate::focus::{Focus, PaneId, Target};
pub use myr_layout::{Comparison, Condition, Dimension, GridSpec, LayoutSpec};
use ratatui::layout::{Rect, Size};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Region {
    target: Target,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    minimum: Size,
}
/// One validated arrangement of panes in equal cells. Each pane spans a single rectangle.
#[derive(Clone, Debug)]
pub struct Grid {
    columns: usize,
    rows: usize,
    regions: Vec<Region>,
}
/// Membership in the selected grid, independent of whether geometry fits the terminal.
#[derive(Clone, Copy, Debug)]
pub struct PaneAvailability {
    /// The pane's identity, kind, and focus policy. Its area is empty in this list.
    pub target: Target,
    /// Whether the selected grid includes this pane, even if its minimum size cannot fit.
    pub in_grid: bool,
}
/// A screen's default grid, ordered alternatives for other terminal sizes, and floating panes.
#[derive(Clone, Debug)]
pub struct Layout {
    default: Grid,
    variants: Vec<(Condition, Grid)>,
    members: Vec<Target>,
    floating_start: usize,
    retained_only: Vec<PaneId>,
}
/// The first pane whose allocated rectangle falls short of its declared minimum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooSmall {
    /// ID of the pane that needs more space.
    pub pane: PaneId,
    /// Required outer width and height in terminal cells.
    pub minimum: Size,
    /// Width and height in cells allotted to the pane's entire span.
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
    fn bind(
        grid: &myr_layout::Grid,
        catalog: &PaneCatalog,
        settings: &BTreeMap<PaneId, PaneSettings>,
    ) -> Self {
        Self {
            columns: grid.columns(),
            rows: grid.rows(),
            regions: grid
                .regions()
                .iter()
                .map(|region| {
                    let pane = catalog.get(&region.pane).expect("Validated pane catalog");
                    Region {
                        target: Target::new(pane.id, pane.kind)
                            .with_focusable(settings[&pane.id].focusable.value),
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
    /// Yield each pane once in order of first appearance, reading left to right and
    /// top to bottom. Use `targets` to assign rectangles.
    pub fn panes(&self) -> impl Iterator<Item = Target> + '_ {
        self.regions.iter().map(|region| region.target)
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn single_full_span(&self) -> bool {
        matches!(self.regions.as_slice(), [pane] if pane.width == self.columns && pane.height == self.rows)
    }
    /// Assign each target a rectangle in terminal cells within `area`.
    /// Returns `ArrangeError::Pane` for the first pane whose span is too small.
    pub fn targets(&self, area: Rect) -> Result<Vec<Target>, ArrangeError> {
        let columns = allocate(self.columns, area.width);
        let rows = allocate(self.rows, area.height);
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
        settings: &BTreeMap<PaneId, PaneSettings>,
    ) -> Self {
        let default = Grid::bind(layout.default_grid(), catalog, settings);
        let variants: Vec<_> = layout
            .variants()
            .iter()
            .map(|(condition, grid)| (condition.clone(), Grid::bind(grid, catalog, settings)))
            .collect();
        let mut members = Vec::<Target>::new();
        for grid in std::iter::once(&default).chain(variants.iter().map(|(_, grid)| grid)) {
            for target in grid.panes() {
                if !members.iter().any(|member| member.id == target.id) {
                    members.push(target);
                }
            }
        }
        let floating_start = members.len();
        let floats = floating
            .iter()
            .map(String::as_str)
            .chain(["themes", "panes"]);
        for name in floats {
            if let Some(pane) = catalog.get(name)
                && !members.iter().any(|member| member.id == pane.id)
            {
                members.push(
                    Target::new(pane.id, pane.kind)
                        .with_focusable(settings[&pane.id].focusable.value),
                );
            }
        }
        // Removing a placement on reload must not interrupt an already open editor.
        let retained_only = settings
            .iter()
            .filter_map(|(&id, pane)| {
                (pane.focusable.value && !members.iter().any(|target| target.id == id))
                    .then_some(id)
            })
            .collect();
        Self {
            default,
            variants,
            members,
            floating_start,
            retained_only,
        }
    }
    /// Find a pane on this screen, including passive panes and closed floats.
    pub fn target(&self, id: PaneId) -> Option<Target> {
        self.members.iter().find(|target| target.id == id).copied()
    }
    /// Whether this screen can focus the pane at any width, before applying
    /// the host's live [availability](Focus::set_available).
    pub fn is_focusable(&self, id: PaneId) -> bool {
        self.target(id).is_some_and(|target| target.focusable)
    }
    pub(crate) fn retains_float(&self, id: PaneId) -> bool {
        self.is_focusable(id) || self.retained_only.contains(&id)
    }

    pub(crate) fn focus_target(&self, focus: &Focus, id: PaneId) -> Option<Target> {
        self.target(id)
            .filter(|target| target.focusable && focus.is_available(id))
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
        self.members[self.floating_start..].iter().copied()
    }
    /// Collect each pane once across the default grid and its variants, followed by
    /// floating panes, including those currently closed.
    pub fn panes(&self) -> Vec<Target> {
        self.members.clone()
    }
    pub(super) fn members(&self) -> impl Iterator<Item = Target> + Clone + '_ {
        self.members.iter().copied()
    }
    /// Includes panes used by any grid variant and explicitly configured screen floats.
    pub fn availability(&self, terminal: Size) -> Vec<PaneAvailability> {
        let grid = self.select(terminal);
        self.members()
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

/// Geometry must satisfy each pane's declared minimum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrangeError {
    /// A pane needs more columns or rows than its grid span provides.
    Pane(TooSmall),
}
impl std::fmt::Display for ArrangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pane(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for ArrangeError {}
fn allocate(count: usize, available: u16) -> Vec<std::ops::Range<u16>> {
    (0..count)
        .map(|index| {
            let start = u64::from(available) * index as u64 / count as u64;
            let end = u64::from(available) * (index + 1) as u64 / count as u64;
            start as u16..end as u16
        })
        .collect()
}
