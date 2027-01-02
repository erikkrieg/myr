use super::{Table, TableSession, sort_binding};
use crate::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult},
    focus::{Context, Kind, Mode, PaneId},
    input_area::{InputArea, InputPlacement, InputPresentation, InputScope},
    keys::{Action, Binding, CommandScope, Dispatch, Key, Keymap, KeymapOptions, Keys},
    pane::{self, Placement},
    picker::{Item, Picker},
    selection::Rows,
    theme::{InterfaceStyle, Role},
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    text::{Line, Span},
    widgets::Paragraph,
};
use std::time::Instant;
use unicode_width::UnicodeWidthStr;

/// Interaction policy, independent of the app's optional configuration schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableOptions {
    /// Allow editing the filter query. Enabled by default.
    pub filtering: bool,
    /// Offer sort controls on sortable tables. Enabled by default.
    pub sorting: bool,
    /// Enable row marks and visual selection, including for tables without activation.
    pub multi_select: bool,
    /// Send the focused row's ID on acceptance. Disabled by default.
    pub activate: bool,
    /// Where the query editor appears within the pane. Defaults to `BottomBorder`.
    pub filter_input: InputPresentation,
}
impl Default for TableOptions {
    fn default() -> Self {
        Self {
            filtering: true,
            sorting: true,
            multi_select: true,
            activate: false,
            filter_input: InputPresentation::BottomBorder,
        }
    }
}

impl TableOptions {
    /// Expose just `filtering` and `sorting` as boolean pane settings, using
    /// this table's defaults. All other interaction policies stay app-owned.
    pub fn filter_sort_settings(self) -> crate::layout::WidgetSettings {
        use crate::layout::{Options, WidgetSettings};
        let settings = WidgetSettings::new(
            Options::object([
                ("filtering", self.filtering.into()),
                ("sorting", self.sorting.into()),
            ]),
            move |values| {
                values.only(&["filtering", "sorting"])?;
                Ok(Self {
                    filtering: values.get("filtering")?.boolean()?.value,
                    sorting: values.get("sorting")?.boolean()?.value,
                    ..self
                })
            },
        );
        #[cfg(feature = "layout-config")]
        let settings = settings.with_catalog_settings(Self::filter_sort_descriptors());
        settings
    }

    /// The two boolean settings exported by [`Self::filter_sort_settings`].
    /// Reuse them when a pane combines these options with custom settings.
    #[cfg(feature = "layout-config")]
    pub fn filter_sort_descriptors() -> [crate::layout::catalog::Setting; 2] {
        use crate::layout::catalog::{Kind, Setting};
        [
            Setting::new("filtering", Kind::Boolean, "Allow filtering rows"),
            Setting::new("sorting", Kind::Boolean, "Allow sorting rows"),
        ]
    }

    /// Returns whether both this policy and the session's table allow sorting.
    pub fn sorting_enabled<Id: Ord + Clone>(&self, session: &TableSession<Id>) -> bool {
        self.sorting && session.table.sorting_enabled()
    }
    /// Shared row/filter/sort actions for a custom table presentation and its help.
    pub fn bindings<Id: Ord + Clone>(
        &self,
        session: &TableSession<Id>,
        pane: PaneId,
    ) -> Vec<Binding> {
        let mut bindings: Vec<_> = Keymap::standard()
            .into_iter()
            .filter(|b| b.kind == Some(Kind::Rows))
            .filter(|b| match b.action {
                Action::Filter => self.filtering,
                Action::Toggle | Action::Visual => self.multi_select,
                Action::Accept => self.activate,
                _ => true,
            })
            .map(|b| b.pane(pane))
            .collect();
        if self.sorting_enabled(session) {
            bindings.push(sort_binding(pane));
        }
        bindings.push(
            Binding::new(
                vec![Key::code(KeyCode::Esc)],
                Action::Escape,
                "Cancel table interaction",
            )
            .pane(pane)
            .command_scope(CommandScope::Pane)
            .modes(&[Mode::Normal, Mode::Visual, Mode::Filter]),
        );
        for binding in &mut bindings {
            if binding.action == Action::Accept {
                binding.modes.retain(|mode| *mode != Mode::Filter);
            }
        }
        if self.filtering {
            bindings.push(
                Binding::new(
                    vec![Key::code(KeyCode::Enter)],
                    Action::Accept,
                    "Accept filter",
                )
                .pane(pane)
                .command_scope(CommandScope::Pane)
                .modes(&[Mode::Filter]),
            );
        }
        bindings
    }
    /// Labels for a host-owned control row. Placement and mouse targets stay with the host.
    pub fn hints<Id: Ord + Clone>(
        &self,
        session: &TableSession<Id>,
    ) -> Vec<(&'static str, String)> {
        let mut hints = Vec::new();
        if self.filtering {
            let query = session.picker.query.value();
            hints.push((
                "/",
                format!("Filter: {}", if query.is_empty() { "—" } else { query }),
            ));
        }
        if session.filter.is_none()
            && self.sorting_enabled(session)
            && let Some(label) = session.table.sort_label(session.sort)
        {
            hints.push(("s", format!("Sort: {label}")));
        }
        hints
    }
    /// Route table actions with this policy. Sorting is a host-presented picker;
    /// handle `Action::Sort` by opening `SortPicker` at the desired location.
    pub fn event<Id: Ord + Clone>(
        &self,
        session: &mut TableSession<Id>,
        event: Event,
        now: Instant,
    ) -> Outcome<Id> {
        match event {
            Event::Action(Action::Sort, _) => Outcome::Ignored,
            Event::Action(Action::Filter, _) if !self.filtering => Outcome::Ignored,
            Event::Action(Action::Toggle | Action::Visual, _) if !self.multi_select => {
                Outcome::Ignored
            }
            Event::Action(Action::Accept, _) if !self.activate && session.filter.is_none() => {
                Outcome::Ignored
            }
            event => session.event(event, now),
        }
    }
}

/// A sort chooser usable in a host's ordinary pane or overlay.
/// Use `into_parts` when the host already routes `ChoiceDialog` interactions.
pub struct SortPicker {
    /// Dialog that returns the selected choice's original index, even after filtering.
    pub dialog: ChoiceDialog<usize>,
    /// Maps the accepted ID to a sort request and checks it against the current table.
    pub selection: SortSelection,
}
/// Captured choices checked against the current schema before applying a selection.
pub struct SortSelection {
    choices: Vec<super::SortChoice>,
}
impl SortSelection {
    /// Returns whether sorting remains enabled with the same choices in the same order.
    pub fn is_current<Id: Ord + Clone>(&self, session: &TableSession<Id>) -> bool {
        session.table.sorting_enabled() && self.choices == session.table.sort_choices()
    }
    /// Applies the sort at the zero-based `index` returned by `ChoiceResult::Accept`.
    /// Returns an error if the choices changed, sorting is disabled, the index is out
    /// of range or the session cannot apply the sort.
    pub fn apply<Id: Ord + Clone>(
        &self,
        session: &mut TableSession<Id>,
        index: usize,
    ) -> Result<(), &'static str> {
        if !self.is_current(session) {
            return Err("Sort choices no longer match the table");
        }
        let choice = self.choices.get(index).ok_or("Unknown sort choice")?;
        session.set_sort(choice.sort)
    }
}
impl SortPicker {
    /// Builds a titled chooser for `pane` with the current sort selected when available.
    /// Returns `None` if sorting is disabled or the table offers no choices.
    pub fn new<Id: Ord + Clone>(
        pane: PaneId,
        title: impl Into<String>,
        session: &TableSession<Id>,
    ) -> Option<Self> {
        if !session.table.sorting_enabled() {
            return None;
        }
        let choices = session.table.sort_choices();
        if choices.is_empty() {
            return None;
        }
        let mut picker = Picker::new(
            choices
                .iter()
                .enumerate()
                .map(|(i, c)| Item::new(i, &c.label, ""))
                .collect(),
        )
        .expect("Enumerated choices");
        if let Some(index) = choices
            .iter()
            .position(|c| Some(c.sort) == session.sort.or(session.table.default_sort()))
        {
            picker.rows.select(&index);
        }
        let table = Table::new(
            vec![super::Column::text("", |label: &String| label.clone().into()).unsortable()],
            choices
                .iter()
                .enumerate()
                .map(|(i, c)| (i, c.label.clone()))
                .collect(),
            None,
        )
        .expect("Enumerated choices")
        .without_header();
        Some(Self {
            dialog: ChoiceDialog::new(pane, title, picker, table),
            selection: SortSelection { choices },
        })
    }
    /// Separates the dialog from its choices so the host can route events and pass
    /// the accepted ID to `SortSelection::apply`.
    pub fn into_parts(self) -> (ChoiceDialog<usize>, SortSelection) {
        (self.dialog, self.selection)
    }
}

/// Retained table controls, filter input and sort selection. Domain records stay in the app.
pub struct TableWidget<Id: Ord> {
    /// Retained query, row state and sort choice together with the formatted table.
    pub session: TableSession<Id>,
    options: TableOptions,
    controls_on_bottom_border: bool,
    sort: Option<SortPicker>,
    keys: Keys,
    body: Rect,
    filter_control: Rect,
    sort_control: Rect,
    sort_area: Rect,
    empty: String,
}
impl<Id: Ord + Clone> TableWidget<Id> {
    /// Builds a searchable table, applies its default sort and focuses the first row.
    /// Items may cover a subset of the formatted rows. Use [`Self::new`] for a
    /// preconfigured picker or application filtering.
    ///
    /// # Errors
    ///
    /// Returns an error for duplicate item IDs, missing cells or an invalid initial sort.
    ///
    /// # Examples
    ///
    /// ```
    /// use myr::{picker::Item, table::{Column, Table, TableWidget}};
    ///
    /// let table = Table::new(
    ///     vec![Column::text("City", |city: &&str| city.to_string().into()).unsortable()],
    ///     vec![(1, "Oslo"), (2, "Lima")], None,
    /// )?;
    /// let items = vec![Item::new(1, "Oslo", "Norway"), Item::new(2, "Lima", "Peru")];
    /// let mut cities = TableWidget::from_items(table, items)?;
    /// cities.rows_mut().select(&2);
    /// assert_eq!(cities.rows().current(), Some(&2));
    /// # Ok::<(), &'static str>(())
    /// ```
    pub fn from_items(table: Table<Id>, items: Vec<Item<Id>>) -> Result<Self, &'static str> {
        Ok(Self::new(TableSession::new(table, Picker::new(items)?)?))
    }
    /// Takes ownership of the session and adds controls using `TableOptions::default`.
    pub fn new(session: TableSession<Id>) -> Self {
        Self {
            session,
            options: TableOptions::default(),
            controls_on_bottom_border: false,
            sort: None,
            keys: Keys::default(),
            body: Rect::default(),
            filter_control: Rect::default(),
            sort_control: Rect::default(),
            sort_area: Rect::default(),
            empty: "No rows".into(),
        }
    }
    /// The visible IDs, cursor, marks and visual selection.
    pub fn rows(&self) -> &Rows<Id> {
        &self.session.picker.rows
    }
    /// Access the retained rows to move the cursor or change the selection.
    pub fn rows_mut(&mut self) -> &mut Rows<Id> {
        &mut self.session.picker.rows
    }
    /// Sets the message for an empty table with no query. Defaults to `No rows`.
    pub fn with_empty_message(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }
    /// Put the filter and sort controls on the bottom border even in Classic.
    /// Other interface styles do this automatically. A borderless pane uses its last row.
    /// While filtering, the query editor takes the place of the controls.
    pub fn with_controls_on_bottom_border(mut self) -> Self {
        self.controls_on_bottom_border = true;
        self
    }
    /// Returns a copy of the current interaction settings.
    pub fn options(&self) -> TableOptions {
        self.options
    }
    /// Returns whether the widget's options and table both allow sorting.
    pub fn sorting_enabled(&self) -> bool {
        self.options.sorting && self.session.table.sorting_enabled()
    }
    /// Returns whether the sort picker is handling input.
    pub fn sort_is_open(&self) -> bool {
        self.sort.is_some()
    }
    /// Returns whether the user is editing the filter or choosing a sort order.
    pub fn is_editing(&self) -> bool {
        self.sort.is_some() || self.session.filter.is_some()
    }
    /// Replaces the local table and items while keeping the query, surviving marks and
    /// cursor where possible. Closes the sort picker if its choices are no longer valid.
    ///
    /// Returns an error for application filtering, duplicate item IDs, missing table rows
    /// or an unavailable retained sort. On error the widget keeps its previous data.
    pub fn replace_items(
        &mut self,
        table: Table<Id>,
        items: Vec<Item<Id>>,
    ) -> Result<(), &'static str> {
        self.session.replace_items(table, items)?;
        self.cancel_stale_sort();
        Ok(())
    }
    /// Rebuilds only the search index. Keep the same formatted cells and ranks
    /// when changing which rows are searchable or updating their search text.
    /// The current query and the query restored by Escape both use the new items.
    ///
    /// Fails without changing the widget under the same conditions as [`Self::replace_items`].
    pub fn replace_search_items(&mut self, items: Vec<Item<Id>>) -> Result<(), &'static str> {
        self.session.update_items(None, items)
    }
    /// Refreshes live readings. Pass `None` to reuse the current search index if
    /// IDs and search text are unchanged, or `Some(items)` to rebuild it.
    /// A visual range follows its endpoints by ID while both remain visible.
    /// If either disappears the range ends and surviving explicit marks remain.
    ///
    /// Fails without changing the widget under the same conditions as [`Self::replace_items`].
    pub fn refresh(
        &mut self,
        table: Table<Id>,
        items: Option<Vec<Item<Id>>>,
    ) -> Result<(), &'static str> {
        self.refresh_with(|session| match items {
            Some(items) => session.replace_items(table, items),
            None => session.refresh_cells(table),
        })
    }

    pub(super) fn refresh_with(
        &mut self,
        update: impl FnOnce(&mut TableSession<Id>) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let endpoints = self.rows().visual_endpoints();
        update(&mut self.session)?;
        if let Some((anchor, cursor)) = endpoints {
            self.rows_mut().restore_visual(&anchor, &cursor);
        }
        self.cancel_stale_sort();
        Ok(())
    }
    pub(super) fn clear_controls(&mut self) {
        self.keys.reset();
        self.sort = None;
        self.body = Rect::default();
        self.filter_control = Rect::default();
        self.sort_control = Rect::default();
        self.sort_area = Rect::default();
    }
    fn border_controls(&mut self, frame: &mut Frame, view: &View, row: Rect) {
        let theme = view.theme;
        let sort = self
            .sorting_enabled()
            .then(|| self.session.table.sort_label(self.session.sort))
            .flatten();
        let mut room = usize::from(row.width);
        if let Some(label) = sort {
            let minimum = if self.options.filtering { 5 } else { 0 };
            if room > minimum {
                let status = if room >= minimum + label.width() + 2 {
                    format!("s {label}")
                } else if room >= minimum + 6 {
                    "s Sort".into()
                } else {
                    "s".into()
                };
                let width = status.width() as u16;
                self.sort_control = Rect::new(row.right() - width, row.y, width, 1);
                let label = theme.line(format!(" {status} "), Role::Muted);
                frame.render_widget(
                    label,
                    Rect::new(row.right() - width - 1, row.y, width + 2, 1),
                );
                room = room.saturating_sub(width as usize + 3);
            }
        }
        if self.options.filtering && room > 0 {
            let query = self.session.picker.query.value();
            let text = if query.is_empty() { "Filter" } else { query };
            let mut line = Line::from(theme.span("/", Role::Keybind));
            if room >= 3 {
                line.spans.push(Span::raw(" "));
                line.spans
                    .extend(super::clip(&theme.line(text, Role::Strong), room - 2).spans);
            }
            self.filter_control = Rect::new(row.x, row.y, line.width() as u16, 1);
            line.spans.insert(0, Span::raw(" "));
            line.spans.push(Span::raw(" "));
            frame.render_widget(
                line,
                Rect::new(row.x - 1, row.y, self.filter_control.width + 2, 1),
            );
        }
    }

    fn render_controls(&mut self, frame: &mut Frame, view: &mut View) {
        self.filter_control = Rect::default();
        self.sort_control = Rect::default();
        let bottom = self.controls_on_bottom_border
            || view.theme.interface_style() != InterfaceStyle::Classic;
        if bottom && self.session.filter.is_some()
            || !self.options.filtering && !self.sorting_enabled()
        {
            return;
        }
        let on_border = bottom && view.bordered;
        let mut row = if bottom {
            let controls =
                InputArea::for_view(InputPlacement::bottom_border(), *view, frame.area());
            view.area = controls.body;
            controls.controls_row(frame, view.theme)
        } else {
            Rect {
                height: view.area.height.min(1),
                ..view.area
            }
        };
        if row.is_empty() {
            return;
        }
        if on_border && view.theme.interface_style() != InterfaceStyle::Classic {
            self.border_controls(frame, view, row);
            return;
        }
        let query = self.session.picker.query.value();
        let mut hints = self.options.hints(&self.session);
        let mut controls = Vec::new();
        let reserve_sort = bottom && hints.len() == 2;
        let mut x = row.x;
        for (key, label) in &mut hints {
            if !controls.is_empty() {
                x = x.saturating_add(" · ".width() as u16);
            }
            let mut available = usize::from(row.right().saturating_sub(x));
            if reserve_sort && *key == "/" && available >= "/ … · s Sort".width() {
                available -= " · s Sort".width();
            }
            let prefix = key.width() + 1;
            if available < key.width() {
                break;
            }
            if prefix + label.width() > available {
                match *key {
                    "s" if available >= prefix + "Sort".width() => *label = "Sort".into(),
                    "s" if !controls.is_empty() => break,
                    "/" if !query.is_empty() && available > prefix => {
                        let text = if available >= prefix + "Filter: …".width() {
                            label.as_str()
                        } else {
                            query
                        };
                        *label = super::clip(&text.into(), available - prefix).to_string();
                    }
                    "/" if available >= prefix + "Filter".width() => *label = "Filter".into(),
                    _ => label.clear(),
                }
            }
            let width = key.width() + usize::from(!label.is_empty()) + label.width();
            let area = Rect::new(x, row.y, width as u16, 1);
            if *key == "/" {
                self.filter_control = area;
            } else {
                self.sort_control = area;
            }
            x = area.right();
            controls.push((*key, label.as_str()));
        }
        if !controls.is_empty() {
            let mut line = view.theme.hint_line(&controls);
            if self.session.filter.is_some()
                && self.sorting_enabled()
                && let Some(label) = self.session.table.sort_label(self.session.sort)
            {
                let status = view.theme.span(format!(" · {label}"), Role::Muted);
                if line.width() + status.width() <= usize::from(row.width) {
                    line.spans.push(status);
                }
            }
            if on_border {
                row.x -= 1;
                row.width += 2;
                line.spans.insert(0, view.theme.span(" ", Role::Muted));
                line.spans.push(view.theme.span(" ", Role::Muted));
            } else if !bottom {
                view.area.y += 1;
                view.area.height -= 1;
            }
            frame.render_widget(Paragraph::new(line), row);
        }
    }
    pub(super) fn cancel_stale_sort(&mut self) -> bool {
        let Some(picker) = &self.sort else {
            return false;
        };
        let current = self.sorting_enabled() && picker.selection.is_current(&self.session);
        if current {
            return false;
        }
        self.sort = None;
        self.keys.reset();
        true
    }
    fn open_sort(&mut self) {
        if !self.sorting_enabled() {
            return;
        }
        self.sort = SortPicker::new(PaneId("table-sort"), "sort", &self.session);
        self.keys.reset();
    }
    fn sort_event(&mut self, event: Event, now: Instant) -> Outcome<Id> {
        let picker = self.sort.as_mut().expect("Active sort picker");
        let result = picker
            .dialog
            .event(event, now)
            .message()
            .unwrap_or(ChoiceResult::None);
        match result {
            ChoiceResult::Accept(index) => {
                // A host can replace the projection while the dialog is open.
                let _ = picker.selection.apply(&mut self.session, index);
            }
            ChoiceResult::Close => {}
            ChoiceResult::None => return Outcome::Handled,
        }
        self.sort = None;
        self.keys.reset();
        Outcome::Handled
    }
}
impl<Id: Ord + Clone> Widget for TableWidget<Id> {
    type Settings = TableOptions;
    type Message = Id;
    fn overlay_active(&self) -> bool {
        self.sort.is_some()
    }
    fn copy_regions(&self) -> Option<Vec<ratatui::layout::Rect>> {
        match &self.sort {
            Some(picker) => Some(picker.dialog.picker.rows.copy_regions()),
            None => self.session.copy_regions(),
        }
    }
    fn copy_text(&self) -> Option<String> {
        match &self.sort {
            Some(picker) => Some(picker.dialog.table.copy_text(&picker.dialog.picker.rows)),
            None => self.session.copy_text(),
        }
    }
    fn configure(&mut self, options: &TableOptions) {
        if self.options == *options {
            return;
        }
        if self.options.filtering && !options.filtering {
            self.session.clear_filter();
        }
        if !options.sorting {
            self.sort = None;
        }
        if !options.multi_select {
            self.session.clear_selection();
        }
        self.options = *options;
        self.keys.reset();
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        if let Some(picker) = &self.sort {
            return Some(Context {
                pane,
                ..picker.dialog.context()
            });
        }
        self.session.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if let Some(picker) = &self.sort {
            return picker.dialog.bindings(pane);
        }
        self.options.bindings(&self.session, pane)
    }
    fn render(&mut self, frame: &mut Frame, mut view: View) {
        self.cancel_stale_sort();
        let input = self.session.filter.as_ref().map(|_| {
            InputArea::for_view(
                InputPlacement {
                    scope: InputScope::Pane,
                    presentation: self.options.filter_input,
                },
                view,
                frame.area(),
            )
        });
        if let Some(input) = &input {
            view.area = input.body;
        }
        self.render_controls(frame, &mut view);
        self.body = view.area;
        if self.session.picker.rows.ids().is_empty() {
            frame.render_widget(
                Paragraph::new(view.theme.line(
                    if self.session.picker.query.value().is_empty() {
                        &self.empty
                    } else {
                        "No matching rows"
                    },
                    Role::Muted,
                )),
                view.area,
            );
        } else {
            self.session.render(
                frame,
                View {
                    focused: view.focused && self.sort.is_none(),
                    ..view
                },
            );
        }
        if let (Some(input), Some(filter)) = (input, &self.session.filter) {
            input.render(frame, &filter.input, "/ ", view.focused, view.theme);
        }
        if view.focused
            && let Some(picker) = &mut self.sort
        {
            self.sort_area = Placement::Center {
                width: 64,
                height: (picker.selection.choices.len() + 5).min(24) as u16,
            }
            .area(frame.area());
            pane::overlays::draw(frame, self.sort_area, |frame, area| {
                picker.dialog.render(frame, area, view.theme);
            });
        }
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Id> {
        if self.cancel_stale_sort() {
            return Outcome::Handled;
        }
        if self.sort.is_some() {
            return self.sort_event(event, now);
        }
        let event = match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => return Outcome::Ignored,
            Event::Key(key) if self.session.filter.is_some() => match key.code {
                KeyCode::Enter => Event::Action(Action::Accept, 1),
                KeyCode::Esc => Event::Action(Action::Escape, 1),
                _ => Event::Key(key),
            },
            Event::Key(key) => {
                let pane = PaneId("table-widget");
                let keymap = Keymap::with_options(
                    self.bindings(pane),
                    KeymapOptions {
                        counted_motions: false,
                    },
                )
                .expect("Table bindings");
                match self
                    .keys
                    .feed(&keymap, self.context(pane).unwrap(), key, now)
                {
                    Dispatch::Action(action, count) => Event::Action(action, count.unwrap_or(1)),
                    Dispatch::Pending => return Outcome::Handled,
                    _ => return Outcome::Ignored,
                }
            }
            event => event,
        };
        match event {
            Event::Action(Action::Sort, _)
                if self.sorting_enabled() && self.session.filter.is_none() =>
            {
                self.open_sort();
                Outcome::Handled
            }
            Event::Mouse(mouse) if self.session.filter.is_none() => {
                let point = Position::new(mouse.column, mouse.row);
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    if self.filter_control.contains(point) {
                        self.session.begin_filter();
                        return Outcome::Handled;
                    }
                    if self.sort_control.contains(point) {
                        self.open_sort();
                        return Outcome::Handled;
                    }
                    if let Some(id) = self.session.picker.rows.row_at(point).cloned() {
                        self.session.picker.rows.select(&id);
                        return Outcome::Handled;
                    }
                }
                if self.body.contains(point)
                    && let Some(delta) = crate::scroll::wheel_delta(mouse)
                {
                    self.session.picker.rows.scroll(delta);
                    return Outcome::Handled;
                }
                Outcome::Ignored
            }
            event => self.options.event(&mut self.session, event, now),
        }
    }
}
