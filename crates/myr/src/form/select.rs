use crate::{
    scroll::ScrollMetrics,
    theme::{Role, Theme},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    widgets::Paragraph,
};

/// One choice with a stored value and a display label.
#[derive(Clone, Debug)]
pub struct SelectOption {
    /// Value submitted for this choice. Must be unique within the list.
    pub value: String,
    /// Text shown in the list and when this choice is selected.
    pub label: String,
}
impl SelectOption {
    /// Pairs a form value with the label users see.
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// A single-choice field that previews options while keeping the committed value
/// until the user accepts a choice.
#[derive(Clone, Debug)]
pub struct SelectInput {
    options: Vec<SelectOption>,
    selected: Option<usize>,
    placeholder: String,
    pending: Option<usize>,
    show_unchanged: bool,
    visible: usize,
    rows: Vec<(Rect, usize)>,
}
impl SelectInput {
    /// Selects the option whose stored value exactly matches `value`.
    /// Returns an error for a missing match or duplicate option values.
    pub fn new(options: Vec<SelectOption>, value: &str) -> Result<Self, &'static str> {
        let selected = options
            .iter()
            .position(|o| o.value == value)
            .ok_or("Selected value must match an option")?;
        let mut input = Self::unselected(options, "")?;
        input.selected = Some(selected);
        Ok(input)
    }
    /// Starts with no selection and displays `placeholder` while closed.
    /// Returns an error for an empty list or duplicate option values.
    pub fn unselected(
        options: Vec<SelectOption>,
        placeholder: impl Into<String>,
    ) -> Result<Self, &'static str> {
        if options.is_empty() {
            return Err("A select needs at least one option");
        }
        if options
            .iter()
            .enumerate()
            .any(|(i, o)| options[..i].iter().any(|p| p.value == o.value))
        {
            return Err("Duplicate select option value");
        }
        Ok(Self {
            options,
            selected: None,
            placeholder: placeholder.into(),
            pending: None,
            show_unchanged: false,
            visible: 5,
            rows: vec![],
        })
    }
    /// Borrows the committed value, or `""` if no option is selected.
    /// Moving the highlight changes only `preview_value`.
    pub fn value(&self) -> &str {
        self.selected
            .map(|index| self.options[index].value.as_str())
            .unwrap_or("")
    }
    pub(super) fn accepts_value(&self, value: &str) -> bool {
        self.options.iter().any(|o| o.value == value)
            || (value.is_empty() && !self.placeholder.is_empty())
    }
    pub(super) fn set_value(&mut self, value: &str) {
        self.selected = self.options.iter().position(|o| o.value == value);
        self.pending = None;
    }
    fn option_index(&self, row: usize) -> Option<usize> {
        row.checked_sub(usize::from(self.show_unchanged))
    }
    fn row_count(&self) -> usize {
        self.options.len() + usize::from(self.show_unchanged)
    }
    pub(super) fn has_selection(&self) -> bool {
        self.selected.is_some()
    }
    pub(super) fn is_open(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn label(&self) -> &str {
        self.selected
            .map_or(&self.placeholder, |i| &self.options[i].label)
    }
    fn row_label(&self, row: usize) -> &str {
        self.option_index(row)
            .map_or("Leave unchanged", |i| &self.options[i].label)
    }
    pub(super) fn preview_label(&self) -> Option<&str> {
        self.pending.map(|row| self.row_label(row))
    }
    /// The highlighted option while open, otherwise the committed value.
    pub fn preview_value(&self) -> &str {
        self.pending
            .and_then(|row| self.option_index(row))
            .or(self.selected)
            .map(|i| self.options[i].value.as_str())
            .unwrap_or("")
    }
    /// Commits the option at a screen position and closes the list. Returns
    /// `false` if the list is closed or the position misses the rendered options.
    pub fn choose_at(&mut self, position: Position) -> bool {
        let Some(index) = self
            .rows
            .iter()
            .find(|(area, _)| area.contains(position))
            .map(|(_, i)| *i)
        else {
            return false;
        };
        if self.pending.is_none() {
            return false;
        }
        self.pending = Some(index);
        self.accept();
        true
    }
    /// Opens the list with the committed option highlighted, or the first option
    /// if no choice has been made. Calling again resets the highlight.
    pub fn begin(&mut self) {
        self.show_unchanged = false;
        self.pending = Some(self.selected.unwrap_or(0));
    }
    pub(super) fn begin_unchanged(&mut self) {
        // No stored value represents this row. An empty string can be a real choice.
        self.show_unchanged = true;
        self.pending = Some(0);
    }
    /// Commits the highlighted option and closes the list. Does nothing if closed.
    pub fn accept(&mut self) {
        if let Some(row) = self.pending.take() {
            self.selected = self.option_index(row);
        }
    }
    /// Closes the list and discards the preview, preserving the committed value.
    pub fn cancel(&mut self) {
        self.pending = None;
    }
    /// Moves the highlight with `j`, `k`, Down, Up, Home, or End while open.
    /// Returns `true` only when the highlight moves.
    pub fn edit(&mut self, key: KeyEvent) -> bool {
        let last = self.row_count() - 1;
        let Some(index) = self.pending.as_mut() else {
            return false;
        };
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
        {
            return false;
        }
        let previous = *index;
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => *index = (*index + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => *index = index.saturating_sub(1),
            KeyCode::Home => *index = 0,
            KeyCode::End => *index = last,
            _ => {}
        }
        *index != previous
    }
    /// Moves the highlight by `amount` options when the open list overflows.
    /// Positive values move down. Returns `true` only if the highlight changes.
    pub fn scroll(&mut self, amount: i32) -> bool {
        let rows = self.row_count();
        if self.visible == 0 || rows <= self.visible {
            return false;
        }
        let Some(index) = &mut self.pending else {
            return false;
        };
        let before = *index;
        *index = index.saturating_add_signed(amount as isize).min(rows - 1);
        before != *index
    }
    pub(super) fn height(&self) -> u16 {
        if self.pending.is_some() {
            self.row_count().min(5) as u16
        } else {
            1
        }
    }
    pub(super) fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        self.rows.clear();
        if let Some(index) = self.pending {
            let height = usize::from(area.height);
            self.visible = height;
            let start = index.saturating_sub(height.saturating_sub(1));
            let metrics = ScrollMetrics {
                offset: start,
                visible: height,
                total: self.row_count(),
            };
            let content = metrics.content_area(area);
            for row in (start..metrics.total).take(height) {
                self.rows.push((
                    Rect::new(
                        content.x,
                        content.y + (row - start) as u16,
                        content.width,
                        1,
                    ),
                    row,
                ));
                let line = theme.line(self.row_label(row), Role::Text);
                let style = if row == index {
                    theme.cursor()
                } else {
                    theme.style(Role::Text)
                };
                frame.render_widget(
                    Paragraph::new(line).style(style),
                    Rect::new(
                        content.x,
                        content.y + (row - start) as u16,
                        content.width,
                        1,
                    ),
                );
            }
            metrics.render(frame, area, theme);
        } else {
            let label = self.label();
            let role = if self.selected.is_some() {
                Role::Text
            } else {
                Role::Muted
            };
            frame.render_widget(Paragraph::new(theme.line(format!("{label} ▾"), role)), area);
        }
    }
}
