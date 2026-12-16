use crate::{
    focus::{Focus, PaneId},
    input_area::{CompletionLayout, InputLine, InputPresentation, InputRegions, OverlayStyle},
    pane::{self, Footer, Pane, Placement},
    picker::Picker,
    scroll::ScrollState,
    table::Table,
    theme::{Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Paragraph,
};

/// Presentation is independent of matching, action dispatch and the originating pane.
pub struct PickerView<'a> {
    /// Heading above the results or on the floating picker border.
    pub title: &'a str,
    /// Footer line for shortcuts or other guidance.
    pub hint: Line<'a>,
    /// Heading for the query pane in the floating layout.
    pub prompt_title: &'a str,
    /// Pane ID used to register the query area and check input focus.
    pub prompt: PaneId,
    /// Pane ID for the table of matching items.
    pub results: PaneId,
    /// Pane ID for the preview when the floating layout has room for it.
    pub preview: PaneId,
    /// Caller-owned scroll position for the wrapped preview text.
    pub preview_scroll: &'a mut ScrollState,
    /// Chooses the prompt layout. Floating pickers need 70 interior columns for a preview.
    pub presentation: InputPresentation,
    /// Enables focus area registration, cursor highlighting and the query caret.
    pub active: bool,
}
impl PickerView<'_> {
    /// Draws the prompt and current results using a table keyed by picker item ID.
    /// The floating layout shows a preview when space permits. Other layouts put the
    /// prompt at the bottom. Call `Picker::refresh` separately to apply local matching.
    pub fn render<Id: Ord + Clone>(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        picker: &mut Picker<Id>,
        table: &Table<Id>,
        focus: &mut Focus,
        theme: Theme,
    ) {
        match self.presentation {
            InputPresentation::Reserved
            | InputPresentation::BottomBorder
            | InputPresentation::Overlay(OverlayStyle::Bottom) => {
                self.bottom(frame, area, picker, table, focus, theme)
            }
            InputPresentation::Overlay(OverlayStyle::Floating) => {
                self.floating(frame, area, picker, table, focus, theme)
            }
        }
    }
    fn bottom<Id: Ord + Clone>(
        &self,
        frame: &mut Frame,
        area: Rect,
        picker: &mut Picker<Id>,
        table: &Table<Id>,
        focus: &mut Focus,
        theme: Theme,
    ) {
        let layout = CompletionLayout::new(
            area,
            table.height_for_rows(picker.rows.ids().len().clamp(1, 5)),
        );
        let area = pane::clear_overlay(frame, layout.surface, Placement::Fill);
        let content = Footer::new(self.hint.clone()).render(
            frame,
            Rect {
                height: area.height.saturating_sub(1),
                ..area
            },
        );
        let parts = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(content);
        frame.render_widget(
            Paragraph::new(theme.line(self.title, Role::Accent)),
            parts[0],
        );
        if self.active {
            focus.set_area(self.results, parts[1]);
            focus.set_area(self.prompt, layout.input);
        }
        table.render(frame, parts[1], &mut picker.rows, self.active, theme);
        InputLine {
            title: self.prompt_title,
            prefix: ": ",
            presentation: InputPresentation::Reserved,
            active: self.active && focus.is_focused(self.prompt) && focus.context().mode.is_text(),
        }
        .render(frame, layout.input, &picker.query, theme);
    }

    fn floating<Id: Ord + Clone>(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        picker: &mut Picker<Id>,
        table: &Table<Id>,
        focus: &mut Focus,
        theme: Theme,
    ) {
        let area = pane::clear_overlay(
            frame,
            area,
            Placement::Center {
                width: 110,
                height: 26,
            },
        );
        let content = Pane::new(self.title)
            .footer(Footer::new(self.hint.clone()))
            .render(frame, area, theme);
        let columns = if content.width >= 70 {
            Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)])
                .split(content)
        } else {
            Layout::horizontal([Constraint::Percentage(100), Constraint::Length(0)]).split(content)
        };
        let left = Layout::vertical([Constraint::Min(2), Constraint::Length(3)]).split(columns[0]);
        if self.active {
            focus.set_area(self.results, left[0]);
            focus.set_area(self.prompt, left[1]);
        }
        let results = Pane::new("Results")
            .focused(self.active && focus.is_focused(self.results))
            .controls(theme.line(
                format!(
                    "{} matches · {} marked",
                    picker.rows.ids().len(),
                    picker.rows.marked().len()
                ),
                Role::Muted,
            ))
            .render(frame, left[0], theme);
        let row = table.render(frame, results, &mut picker.rows, self.active, theme);
        pane::row_marker(frame, left[0], row, theme);
        let prompt = Pane::new(self.prompt_title)
            .focused(self.active && focus.is_focused(self.prompt))
            .render(frame, left[1], theme);
        pane::input(
            frame,
            prompt,
            &picker.query,
            self.active && focus.is_focused(self.prompt) && focus.context().mode.is_text(),
            theme,
        );
        if columns[1].width > 0 {
            if self.active {
                focus.set_area(self.preview, columns[1]);
            }
            let preview = Pane::new("Preview")
                .focused(self.active && focus.is_focused(self.preview))
                .render(frame, columns[1], theme);
            let text = picker
                .current()
                .map(|item| {
                    std::iter::once(theme.line(&item.label, Role::Strong))
                        .chain(std::iter::once(Line::default()))
                        .chain(
                            item.preview
                                .lines()
                                .map(|line| theme.line(line, Role::Text)),
                        )
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| vec![theme.line("No matching results", Role::Muted)]);
            self.preview_scroll.render_text(frame, preview, text, theme);
        }
    }
}

/// A single focused option list; the host uses the usual filter mode and input policy.
pub struct ChoiceListView<'a, Id: Ord> {
    /// Formatted rows keyed by the picker's item IDs.
    pub table: &'a Table<Id>,
    /// Heading on the list's border.
    pub title: &'a str,
    /// Pane ID shared by the list and its filter input.
    pub pane: PaneId,
    /// Registers the list for focus and enables highlighting when its pane has focus.
    pub active: bool,
}
impl<Id: Ord + Clone> ChoiceListView<'_, Id> {
    /// Draws the current query and results, registers the pane with `inputs`, and
    /// updates the row viewport to fit the space left by the input.
    pub fn render(
        &self,
        frame: &mut Frame,
        area: Rect,
        picker: &mut Picker<Id>,
        focus: &mut Focus,
        inputs: &mut InputRegions,
        theme: Theme,
    ) {
        let focused = self.active && focus.is_focused(self.pane);
        let query = picker.query.value();
        let content = Pane::new(self.title)
            .focused(focused)
            .controls(Line::from(vec![
                theme.span("/", Role::Keybind),
                theme.span(" Filter: ", Role::Muted),
                theme.span(if query.is_empty() { "—" } else { query }, Role::Muted),
            ]))
            .render(frame, area, theme);
        if self.active {
            focus.set_area(self.pane, area);
        }
        let content = inputs.bordered_pane_content(&[self.pane], area, content);
        let cursor_row = self
            .table
            .render(frame, content, &mut picker.rows, focused, theme);
        pane::row_marker(frame, area, cursor_row, theme);
    }
}
