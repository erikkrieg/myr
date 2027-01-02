mod state;
pub use state::TableState;
mod model;
pub use model::TableModel;
mod selection_events;
pub use selection_events::{SelectionEvent, SelectionTable};
mod composition;
pub use composition::{SortPicker, SortSelection, TableOptions, TableWidget};
mod settings;
pub use settings::{ColumnInfo, TableSettings};
mod session;
pub use session::{Filtering, TableSession};
mod widget;
pub use widget::TableView;
mod cell;
pub use cell::Cell;
mod column;
mod sort;
pub use column::{Column, ColumnBuilder};
pub use sort::{Direction, Sort, SortChoice, sort_binding};

use crate::{
    scroll::ScrollMetrics,
    selection::Rows,
    theme::{InterfaceStyle, Role, Theme},
};
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};
use std::{borrow::Cow, collections::BTreeMap, fmt::Write, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableCursor {
    Active,
    Inactive,
    Hidden,
}

/// How a column uses horizontal space. A visible header always reserves room for its title.
#[derive(Clone, Debug)]
pub enum Width {
    /// Reserve at least `min` terminal cells, then share spare space with other flexible columns.
    Flexible {
        /// Minimum width in terminal cells before sharing any spare space.
        min: usize,
    },
    /// Fit the widest measured cell. By default this includes every body and footer row.
    Content,
}
#[derive(Clone, Debug, Default)]
enum ColumnSizing {
    #[default]
    Default,
    Viewport,
    Dataset(Vec<usize>),
}

fn column_widths<'a>(
    columns: impl Iterator<Item = &'a column::Layout>,
    rows: impl Iterator<Item = &'a Vec<Cell>> + Clone,
) -> Vec<usize> {
    columns
        .enumerate()
        .map(|(i, column)| match column.width {
            Width::Flexible { min } => min,
            Width::Content => rows.clone().map(|row| row[i].width()).max().unwrap_or(0),
        })
        .collect()
}

/// Formatted cells and sort ranks indexed by stable row ID. Supply `Rows` separately
/// to control display order, cursor position and selection. Clones share the
/// formatted rows and typed ranks until a layout or projection changes them.
#[derive(Clone, Debug)]
pub struct Table<Id: Ord> {
    columns: Vec<column::Layout>,
    rows: Arc<BTreeMap<Id, Vec<Cell>>>,
    copy_only: BTreeMap<Id, Vec<Cell>>,
    widths: Vec<usize>,
    footer: Vec<Vec<Cell>>,
    show_header: bool,
    // All sortable columns share this sorted ID order. Restoring hidden
    // display cells on filter cancellation cannot give them typed keys.
    rank_ids: Arc<Vec<Id>>,
    sort_ranks: Vec<Option<Arc<Vec<usize>>>>,
    default_sort: Option<Sort>,
    sorting_enabled: bool,
    sizing: ColumnSizing,
}
impl<Id: Ord + Clone> Table<Id> {
    /// Consumes `(id, record)` pairs and formats each record once per column.
    /// The table retains cells and sort ranks, so records may borrow application data.
    ///
    /// Returns an error for duplicate IDs, no columns or a footer whose length differs
    /// from the column count. Only sortable columns may declare a default. If any
    /// column is sortable, exactly one must declare a default, even for an empty table.
    pub fn new<R>(
        columns: Vec<Column<'_, R>>,
        mut rows: Vec<(Id, R)>,
        footer: Option<Vec<Line<'static>>>,
    ) -> Result<Self, &'static str> {
        if columns.is_empty() {
            return Err("A table needs columns");
        }
        if footer
            .as_ref()
            .is_some_and(|values| values.len() != columns.len())
        {
            return Err("Footer and column lengths differ");
        }
        let mut default_sort = None;
        for (index, column) in columns.iter().enumerate() {
            if let Some(direction) = column.default_sort {
                if column.rank.is_none() {
                    return Err("Default sort column must be sortable");
                }
                if default_sort
                    .replace(Sort {
                        column: index,
                        direction,
                    })
                    .is_some()
                {
                    return Err("A table must not have multiple default sort columns");
                }
            }
        }
        if default_sort.is_none() && columns.iter().any(|column| column.rank.is_some()) {
            return Err("A sortable table requires a default sort column and direction");
        }
        rows.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        if rows.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("Duplicate table row identity");
        }
        let (rank_ids, values): (Vec<_>, Vec<_>) = if default_sort.is_some() {
            rows.iter().map(|(id, row)| (id.clone(), row)).unzip()
        } else {
            (Vec::new(), Vec::new())
        };
        let sort_ranks = columns
            .iter()
            .map(|column| column.rank.as_ref().map(|rank| Arc::new(rank(&values))))
            .collect();
        let footer: Vec<Vec<Cell>> = footer
            .into_iter()
            .map(|row| row.into_iter().map(Cell::from).collect())
            .collect();
        let mut widths = column_widths(columns.iter().map(|col| &col.layout), footer.iter());
        let rows: BTreeMap<_, Vec<_>> = rows
            .into_iter()
            .map(|(id, row)| {
                let cells = columns
                    .iter()
                    .zip(&mut widths)
                    .map(|(column, width)| {
                        let cell = (column.display)(&row);
                        if matches!(column.layout.width, Width::Content) {
                            *width = (*width).max(cell.width());
                        }
                        cell
                    })
                    .collect();
                (id, cells)
            })
            .collect();
        let columns: Vec<_> = columns.into_iter().map(|column| column.layout).collect();
        Ok(Self {
            columns,
            rows: Arc::new(rows),
            copy_only: BTreeMap::new(),
            widths,
            footer,
            show_header: true,
            rank_ids: Arc::new(rank_ids),
            sort_ranks,
            default_sort,
            sorting_enabled: true,
            sizing: ColumnSizing::Default,
        })
    }
    /// Tab-separated formatted cells, without truncation, style or pane chrome.
    /// Returns empty text for no targets or incomplete data, suppressing clipboard writes.
    /// Use [`Self::try_copy_text`] to distinguish missing formatted rows.
    pub fn copy_text(&self, rows: &Rows<Id>) -> String {
        self.try_copy_text(rows).unwrap_or_default()
    }
    /// Copy marked and visual rows once in display order, then hidden marks in ID order.
    /// Without a selection, copy the focused row. Missing cells fail the entire copy.
    pub fn try_copy_text(&self, rows: &Rows<Id>) -> Result<String, &'static str> {
        let mut text = String::new();
        for (index, id) in rows.copy_targets().enumerate() {
            let cells = self
                .copy_cells(id)
                .ok_or("Missing formatted row for copy")?;
            if index > 0 {
                text.push('\n');
            }
            for (column, cell) in cells.iter().enumerate() {
                if column > 0 {
                    text.push('\t');
                }
                write!(text, "{cell}").expect("Writing to a String cannot fail");
            }
        }
        Ok(text)
    }
    fn copy_cells(&self, id: &Id) -> Option<&[Cell]> {
        self.rows
            .get(id)
            .or_else(|| self.copy_only.get(id))
            .map(Vec::as_slice)
    }
    fn copy_regions(&self, rows: &Rows<Id>) -> Vec<Rect> {
        if rows.copy_targets().any(|id| self.copy_cells(id).is_none()) {
            return Vec::new();
        }
        rows.copy_regions()
    }
    /// Fit columns to cached cells in the current viewport, headers and totals.
    /// Widths may change as the user scrolls; row identity and sorting are unchanged.
    pub fn fit_viewport_columns(mut self) -> Self {
        self.sizing = ColumnSizing::Viewport;
        self
    }
    /// Fit to all retained cells and current footers, with a permanent scrollbar gutter.
    /// Scrolling, filtering and later footer updates preserve this sizing demand.
    /// Supply footer sizing bounds before calling; later wider values use normal clipping.
    /// Call again after replacing the dataset to capture new demand. Pane resizing still
    /// reallocates available space, and column projections retain the corresponding demand.
    pub fn fit_dataset_columns(mut self) -> Self {
        self.sizing = ColumnSizing::Dataset(
            self.content_widths(self.rows.values().chain(self.footer.iter())),
        );
        self
    }
    /// Disables sorting while retaining sort ranks and the default order for later use.
    pub fn without_sorting(mut self) -> Self {
        self.sorting_enabled = false;
        self
    }
    /// Toggle interaction without discarding typed sort values or the declared default.
    pub fn set_sorting_enabled(&mut self, enabled: bool) -> Result<(), &'static str> {
        if enabled && self.default_sort.is_none() && self.sort_ranks.iter().any(Option::is_some) {
            return Err("A sortable table requires a displayed default sort column");
        }
        self.sorting_enabled = enabled;
        Ok(())
    }
    /// Returns whether sorting is enabled and the table has a default sort column.
    pub fn sorting_enabled(&self) -> bool {
        self.sorting_enabled && self.default_sort.is_some()
    }
    /// Apply a validated projection to a fresh table, retaining typed sort ranks and styles.
    pub fn with_layout(mut self, settings: &TableSettings) -> Result<Self, &'static str> {
        let mut indices = Vec::new();
        for name in &settings.columns.value {
            let matches: Vec<_> = self
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| &c.title == name)
                .map(|(i, _)| i)
                .collect();
            if matches.len() != 1 || indices.contains(&matches[0]) {
                return Err("Unknown, ambiguous or repeated column");
            }
            indices.push(matches[0]);
        }
        if indices.is_empty() {
            return Err("A table needs columns");
        }
        let sort = settings
            .columns
            .value
            .iter()
            .position(|name| *name == settings.sort_column.value)
            .map(|column| Sort {
                column,
                direction: settings.sort_direction.value,
            });
        if settings.sort_enabled.value && sort.is_none() {
            return Err("A sortable table requires a displayed default sort column");
        }
        let sort = sort.filter(|sort| self.sort_ranks[indices[sort.column]].is_some());
        if settings.sort_enabled.value && sort.is_none() {
            return Err("Default sort column must be sortable");
        }
        self.default_sort = sort;
        self.sorting_enabled = settings.sort_enabled.value;
        if indices.iter().copied().eq(0..self.columns.len()) {
            return Ok(self);
        }
        self.widths = indices.iter().map(|i| self.widths[*i]).collect();
        self.columns = indices.iter().map(|i| self.columns[*i].clone()).collect();
        if let ColumnSizing::Dataset(widths) = &mut self.sizing {
            *widths = indices.iter().map(|i| widths[*i]).collect();
        }
        self.sort_ranks = indices.iter().map(|i| self.sort_ranks[*i].take()).collect();
        for row in Arc::make_mut(&mut self.rows)
            .values_mut()
            .chain(self.copy_only.values_mut())
            .chain(self.footer.iter_mut())
        {
            *row = indices
                .iter()
                .map(|i| std::mem::take(&mut row[*i]))
                .collect();
        }
        Ok(self)
    }
    /// Replace totals with column-aligned rows below one shared rule.
    pub fn with_footer_rows(self, rows: Vec<Vec<Line<'static>>>) -> Result<Self, &'static str> {
        self.with_footer_cells(
            rows.into_iter()
                .map(|row| row.into_iter().map(Cell::from).collect())
                .collect(),
        )
    }
    /// Replace totals with semantic cells, resolving roles against the theme on each draw.
    /// Each row must have one cell per column. Footer cells participate in column sizing,
    /// follow column alignment and projection, and are excluded from row selection and copying.
    /// Dataset fitting retains its captured demand until [`Self::fit_dataset_columns`] is called again.
    pub fn with_footer_cells(mut self, rows: Vec<Vec<Cell>>) -> Result<Self, &'static str> {
        if rows.iter().any(|row| row.len() != self.columns.len()) {
            return Err("Footer and column lengths differ");
        }
        self.footer = rows;
        self.measure_columns();
        Ok(self)
    }
    fn measure_columns(&mut self) {
        self.widths = column_widths(
            self.columns.iter(),
            self.rows.values().chain(self.footer.iter()),
        );
    }
    fn content_widths<'a>(&self, rows: impl Iterator<Item = &'a Vec<Cell>>) -> Vec<usize> {
        let mut widths = vec![0; self.columns.len()];
        for row in rows {
            for (width, cell) in widths.iter_mut().zip(row) {
                *width = (*width).max(cell.width());
            }
        }
        widths
    }
    /// Retained totals in column order, before theme resolution and column projection.
    pub fn footer_cells(&self) -> &[Vec<Cell>] {
        &self.footer
    }
    fn footer_height(&self) -> usize {
        self.footer
            .len()
            .saturating_add(usize::from(!self.footer.is_empty()))
    }
    /// Hides the column titles and their separator, freeing two terminal rows.
    pub fn without_header(mut self) -> Self {
        self.show_header = false;
        self
    }
    /// Returns the height in terminal lines for `rows` body rows plus any header,
    /// footer and separators. The result saturates at `u16::MAX`.
    pub fn height_for_rows(&self, rows: usize) -> u16 {
        rows.saturating_add(usize::from(self.show_header) * 2)
            .saturating_add(self.footer_height())
            .min(u16::MAX as usize) as u16
    }
    /// The required initial order for sortable tables; absent for unsortable lists.
    pub fn default_sort(&self) -> Option<Sort> {
        self.default_sort.filter(|_| self.sorting_enabled)
    }
    /// Lists both directions for each sortable column in column order, ascending first.
    /// Returns an empty list when sorting is disabled.
    pub fn sort_choices(&self) -> Vec<SortChoice> {
        self.columns
            .iter()
            .enumerate()
            .filter(|(column, _)| self.sorting_enabled && self.sort_ranks[*column].is_some())
            .flat_map(|(column, value)| {
                [Direction::Ascending, Direction::Descending].map(|direction| SortChoice {
                    sort: Sort { column, direction },
                    column_name: value.title.clone(),
                    label: format!(
                        "{} {} · {}",
                        value.title,
                        direction.symbol(),
                        direction.label()
                    ),
                })
            })
            .collect()
    }
    /// Formats the column title and direction arrow. Pass `None` to use the default.
    /// Returns `None` if sorting is disabled, the requested column is unknown or
    /// unsortable, or a requested default is missing.
    pub fn sort_label(&self, sort: impl Into<Option<Sort>>) -> Option<String> {
        if !self.sorting_enabled {
            return None;
        }
        let sort = sort.into().or(self.default_sort)?;
        self.columns
            .get(sort.column)
            .filter(|_| self.sort_ranks[sort.column].is_some())
            .map(|column| format!("{} {}", column.title, sort.direction.symbol()))
    }
    /// Reorder visible IDs using the override or declared default; preserve cursor and marks.
    pub fn sort(
        &self,
        state: &mut Rows<Id>,
        sort: impl Into<Option<Sort>>,
    ) -> Result<(), &'static str> {
        let Some(sort) = sort.into().or(self.default_sort()) else {
            return Ok(());
        };
        state.set_visible(self.sorted_ids(state.ids(), sort)?)
    }
    fn sorted_ids(&self, ids: &[Id], sort: Sort) -> Result<Vec<Id>, &'static str> {
        if !self.sorting_enabled {
            return Err("Sorting is disabled");
        }
        let ranks = self
            .sort_ranks
            .get(sort.column)
            .ok_or("Unknown sort column")?
            .as_ref()
            .ok_or("Column is not sortable")?;
        let mut ordered: Vec<_> = if ids == self.rank_ids.as_slice() {
            ranks.iter().copied().zip(ids).collect()
        } else {
            ids.iter()
                .map(|id| {
                    self.rank_ids
                        .binary_search(id)
                        .map(|index| (ranks[index], id))
                        .map_err(|_| "Sorted rows must belong to the table")
                })
                .collect::<Result<_, _>>()?
        };
        match sort.direction {
            Direction::Ascending => ordered.sort_by_key(|&(rank, _)| rank),
            Direction::Descending => ordered.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank)),
        }
        Ok(ordered.into_iter().map(|(_, id)| id.clone()).collect())
    }
    /// Returns the focused row's bounds for optional decorations owned by the host pane.
    pub fn render(
        &self,
        frame: &mut Frame,
        area: Rect,
        state: &mut Rows<Id>,
        focused: bool,
        theme: Theme,
    ) -> Option<Rect> {
        let cursor = if focused {
            TableCursor::Active
        } else {
            TableCursor::Hidden
        };
        self.render_sorted(frame, area, state, cursor, theme, None)
    }

    fn render_sorted(
        &self,
        frame: &mut Frame,
        area: Rect,
        state: &mut Rows<Id>,
        cursor: TableCursor,
        theme: Theme,
        sort: Option<Sort>,
    ) -> Option<Rect> {
        state.clear_row_areas();
        if area.is_empty() {
            return None;
        }
        let header_height = if self.show_header { 2 } else { 0 };
        let footer_height = self.footer_height();
        let body_height = (area.height as usize)
            .saturating_sub(header_height as usize)
            .saturating_sub(footer_height);
        let track = Rect::new(
            area.x,
            area.y + area.height.min(header_height),
            area.width,
            body_height as u16,
        );
        let area = if matches!(self.sizing, ColumnSizing::Dataset(_)) {
            Rect {
                width: area.width.saturating_sub(2),
                ..area
            }
        } else {
            ScrollMetrics {
                offset: 0,
                visible: body_height,
                total: state.ids().len(),
            }
            .content_area(area)
        };
        let range = state.viewport(body_height);
        let desired = match &self.sizing {
            ColumnSizing::Default => vec![],
            ColumnSizing::Dataset(widths) => widths.clone(),
            ColumnSizing::Viewport => self.content_widths(
                state.ids()[range.clone()]
                    .iter()
                    .filter_map(|id| self.rows.get(id))
                    .chain(self.footer.iter()),
            ),
        };
        let fit_content = !matches!(self.sizing, ColumnSizing::Default);
        let mut active: Vec<_> = (0..self.columns.len()).collect();
        let mut widths = self.widths.clone();
        if fit_content {
            for (i, column) in self.columns.iter().enumerate() {
                if matches!(column.width, Width::Content) {
                    widths[i] = desired[i];
                }
            }
        }
        if self.show_header {
            for (width, column) in widths.iter_mut().zip(&self.columns) {
                *width = (*width).max(column.title.width());
            }
        }
        let total = |active: &[usize], widths: &[usize]| {
            active.iter().map(|i| widths[*i]).sum::<usize>() + active.len().saturating_sub(1) * 2
        };
        while total(&active, &widths) > area.width as usize {
            let Some(index) = active.iter().rposition(|i| self.columns[*i].optional) else {
                break;
            };
            active.remove(index);
        }
        if total(&active, &widths) > area.width as usize {
            frame.render_widget(Paragraph::new("Widen pane to show all values."), area);
            return None;
        }
        let flexible: Vec<_> = active
            .iter()
            .copied()
            .filter(|i| matches!(self.columns[*i].width, Width::Flexible { .. }))
            .collect();
        let mut extra = area.width as usize - total(&active, &widths);
        if fit_content {
            while extra > 0 {
                let hungry = flexible
                    .iter()
                    .copied()
                    .filter(|i| widths[*i] < desired[*i])
                    .collect::<Vec<_>>();
                if hungry.is_empty() {
                    break;
                }
                let share = (extra / hungry.len()).max(1);
                for i in hungry {
                    let grow = (desired[i] - widths[i]).min(share).min(extra);
                    widths[i] += grow;
                    extra -= grow;
                }
            }
        }
        for (n, i) in flexible.iter().enumerate() {
            let grow = extra / (flexible.len() - n);
            widths[*i] += grow;
            extra -= grow;
        }
        let style = theme.interface_style();
        if self.show_header && style == InterfaceStyle::Desktop {
            frame
                .buffer_mut()
                .set_style(Rect { height: 1, ..area }, theme.band());
        }
        let render_row =
            |frame: &mut Frame, y: u16, values: &[Cell], cursor: TableCursor, marked: bool| {
                if y >= area.bottom() {
                    return;
                }
                let row_area = Rect::new(area.x, y, area.width, 1);
                if let Some(background) = theme.table_row(cursor, marked) {
                    frame.render_widget(Paragraph::new("").style(background), row_area);
                }
                let mut x = area.x;
                for (position, i) in active.iter().enumerate() {
                    let width = widths[*i] as u16;
                    let mut line = clip_line(Cow::Owned(values[*i].resolve(theme)), width as usize);
                    if cursor != TableCursor::Hidden {
                        theme.table_cursor(&mut line, position == 0, cursor);
                    }
                    if marked {
                        theme.on_marked(&mut line);
                    }
                    if let Some(alignment) = self.columns[*i].alignment {
                        line = line.alignment(alignment);
                    }
                    frame.render_widget(Paragraph::new(line), Rect::new(x, y, width, 1));
                    x += width + 2;
                }
            };
        if self.show_header {
            let header_role = match style {
                InterfaceStyle::Commander => Role::Accent3,
                InterfaceStyle::Desktop | InterfaceStyle::Tiles => Role::Strong,
                _ => Role::Muted,
            };
            let header: Vec<_> = self
                .columns
                .iter()
                .enumerate()
                .map(|(index, column)| {
                    let mut title = column.title.clone();
                    if let Some(sort) = sort
                        && self.sorting_enabled
                        && style != InterfaceStyle::Classic
                        && sort.column == index
                        && title.width() + 2 <= widths[index]
                    {
                        title.push_str(&format!(" {}", sort.direction.symbol()));
                    }
                    Cell::new(title, header_role)
                })
                .collect();
            render_row(frame, area.y, &header, TableCursor::Hidden, false);
            if !matches!(style, InterfaceStyle::Desktop | InterfaceStyle::Tiles) {
                rule(
                    frame,
                    Rect::new(
                        area.x,
                        area.y + 1,
                        area.width,
                        area.height.saturating_sub(1).min(1),
                    ),
                    theme,
                );
            }
            if style == InterfaceStyle::Commander {
                let mut x = area.x;
                let divider = theme.rule();
                for index in active.iter().take(active.len().saturating_sub(1)) {
                    x += widths[*index] as u16 + 2;
                    for y in area.y..track.bottom() {
                        let glyph = if y == area.y + 1 { "┼" } else { "│" };
                        if let Some(cell) = frame.buffer_mut().cell_mut((x - 1, y)) {
                            cell.set_symbol(glyph).set_style(divider);
                        }
                    }
                }
            }
        }
        if state.ids().is_empty() && body_height > 0 {
            frame.render_widget(
                Paragraph::new(theme.line("No matching rows", Role::Muted)),
                Rect::new(area.x, area.y + header_height, area.width, 1),
            );
        }
        let mut cursor_area = None;
        for (offset, index) in range.enumerate() {
            let id = state.ids()[index].clone();
            if let Some(values) = self.rows.get(&id) {
                let cursor = if index == state.cursor() {
                    cursor
                } else {
                    TableCursor::Hidden
                };
                let marked = state.is_marked(&id);
                let y = area.y + header_height + offset as u16;
                render_row(frame, y, values, cursor, marked);
                let mut x = area.x;
                let cells = active
                    .iter()
                    .map(|i| {
                        let cell = Rect::new(x, y, widths[*i] as u16, 1);
                        x += cell.width + 2;
                        cell
                    })
                    .collect();
                state.set_row_area(Rect::new(area.x, y, area.width, 1), id, cells);
                if cursor != TableCursor::Hidden {
                    cursor_area = Some(Rect::new(area.x, y, area.width, 1));
                }
            }
        }
        if !self.footer.is_empty() && area.height as usize >= header_height as usize + footer_height
        {
            let top = area.bottom() - footer_height as u16;
            rule(frame, Rect::new(area.x, top, area.width, 1), theme);
            for (offset, row) in self.footer.iter().enumerate() {
                render_row(
                    frame,
                    top + 1 + offset as u16,
                    row,
                    TableCursor::Hidden,
                    false,
                );
            }
        }
        state.scroll_metrics().render(frame, track, theme);
        cursor_area
    }
}
fn rule(frame: &mut Frame, area: Rect, theme: Theme) {
    if !area.is_empty() {
        frame.render_widget(
            Paragraph::new("─".repeat(area.width as usize)).style(
                if theme.interface_style() == InterfaceStyle::Classic {
                    theme.style(Role::Muted)
                } else {
                    theme.rule()
                },
            ),
            area,
        );
    }
}
/// Fits a line into `limit` terminal cells, reserving one cell for `…` when truncated.
/// Keeps whole graphemes within each span and preserves their styles. A zero limit
/// produces no visible text.
pub fn clip<'a>(line: &Line<'a>, limit: usize) -> Line<'a> {
    clip_line(Cow::Borrowed(line), limit)
}

fn clip_line<'a>(line: Cow<'_, Line<'a>>, limit: usize) -> Line<'a> {
    if line.width() <= limit {
        return line.into_owned();
    }
    if limit == 0 {
        return Line::default();
    }
    let mut remaining = limit - 1;
    let mut spans = vec![];
    'spans: for span in &line.spans {
        let mut part = String::new();
        for g in span.content.graphemes(true) {
            if g.width() > remaining {
                spans.push(Span::styled(part, span.style));
                break 'spans;
            }
            remaining -= g.width();
            part.push_str(g);
        }
        spans.push(Span::styled(part, span.style));
    }
    spans.push(Span::raw("…"));
    Line::from(spans).style(line.style)
}

#[cfg(test)]
mod sizing_tests;
