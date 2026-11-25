use super::*;
use myr::{
    button::Button,
    editor::Editor as ExternalEditor,
    form::{Field, Form, SelectInput, SelectOption},
    pane::{Footer, Pane},
    ratatui::{
        layout::{Constraint, Layout},
        widgets::{Paragraph, Wrap},
    },
};
use serde::{Deserialize, Serialize};
use std::process::{Command, ExitStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditKind {
    Form,
    External,
}
pub(super) enum EditWidget {
    Form(Form),
    External(ExternalEditor),
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Values {
    name: String,
    pages: usize,
    description: String,
    kind: String,
}
impl From<&Record> for Values {
    fn from(r: &Record) -> Self {
        Self {
            name: r.name.clone(),
            pages: r.pages,
            description: r.description.clone(),
            kind: r.kind.into(),
        }
    }
}
struct Validation {
    field: PaneId,
    message: String,
}
impl Validation {
    fn new(field: PaneId, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}
pub(super) struct EditSession {
    pub id: usize,
    pub widget: EditWidget,
    original: Values,
    error: Option<String>,
    readable: bool,
    saved: bool,
}
impl EditSession {
    pub fn new(record: &Record, kind: EditKind) -> Self {
        let original = Values::from(record);
        let widget = match kind {
            EditKind::Form => EditWidget::Form(
                Form::new(vec![
                    Field::new(NAME, "Name", &record.name),
                    Field::new(PAGES, "Pages", record.pages.to_string()),
                    Field::textarea(DESCRIPTION, "Description", &record.description, 4),
                    Field::select(
                        RECORD_TYPE,
                        "Type",
                        SelectInput::new(
                            RECORD_TYPES
                                .iter()
                                .map(|value| SelectOption::new(*value, *value))
                                .collect(),
                            record.kind,
                        )
                        .unwrap(),
                    ),
                ])
                .unwrap()
                .with_submit(Button::new(SAVE, "save", 's').unwrap())
                .unwrap(),
            ),
            EditKind::External => {
                let text = format!(
                    "// Save and close your editor to preview. Press s in the TUI to apply.\n{}\n",
                    serde_json::to_string_pretty(&original).unwrap()
                );
                EditWidget::External(ExternalEditor::new("record.json5", text).unwrap())
            }
        };
        Self {
            id: record.id,
            widget,
            original,
            error: None,
            readable: true,
            saved: false,
        }
    }
    pub fn kind(&self) -> EditKind {
        match self.widget {
            EditWidget::Form(_) => EditKind::Form,
            EditWidget::External(_) => EditKind::External,
        }
    }
    pub fn title(&self) -> &'static str {
        match self.widget {
            EditWidget::Form(_) => "Edit record · Form",
            EditWidget::External(_) => "Edit record · $EDITOR",
        }
    }
    pub fn targets(&self) -> Vec<Target> {
        match &self.widget {
            EditWidget::Form(form) => form.targets(),
            EditWidget::External(_) => vec![Target::new(EDITOR, Kind::Preview)],
        }
    }
    pub fn is_dirty(&self) -> bool {
        match &self.widget {
            EditWidget::Form(form) => form.is_dirty(),
            EditWidget::External(editor) => editor.is_dirty(),
        }
    }
    fn values(&self) -> Result<Values, Validation> {
        if !self.readable {
            return Err(Validation::new(
                EDITOR,
                "Reopen EDITOR and close it successfully before saving.",
            ));
        }
        let mut values: Values = match &self.widget {
            EditWidget::External(editor) => json5::from_str(editor.text()).map_err(|error| {
                Validation::new(
                    EDITOR,
                    format!("Invalid JSON5: {error}. Press e to correct it."),
                )
            })?,
            EditWidget::Form(form) => Values {
                name: form.value(NAME).unwrap().into(),
                pages: form.value(PAGES).unwrap().trim().parse().map_err(|_| {
                    Validation::new(PAGES, "Pages must be a whole number from 1 to 100000.")
                })?,
                description: form.value(DESCRIPTION).unwrap().into(),
                kind: form.value(RECORD_TYPE).unwrap().into(),
            },
        };
        values.name = values.name.trim().into();
        if values.name.is_empty() {
            return Err(Validation::new(
                NAME,
                "Name is required. Edit the draft to correct it.",
            ));
        }
        if !(1..=100_000).contains(&values.pages) {
            return Err(Validation::new(
                PAGES,
                "Pages must be a whole number from 1 to 100000.",
            ));
        }
        if !RECORD_TYPES.contains(&values.kind.as_str()) {
            return Err(Validation::new(
                RECORD_TYPE,
                "Type must be Guide, Notes or Reference.",
            ));
        }
        Ok(values)
    }
    pub fn render(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
        input_regions: &mut InputRegions,
    ) {
        let inner = Pane::new(self.title()).render(frame, area, theme);
        let ids = self
            .targets()
            .iter()
            .map(|target| target.id)
            .collect::<Vec<_>>();
        let inner = input_regions.bordered_pane_content(&ids, area, inner);
        let inner = self.footer(focus, theme).render(frame, inner);
        let errors = Constraint::Length(if self.error.is_some() { 3 } else { 1 });
        let constraints = match &self.widget {
            EditWidget::Form(form) => vec![
                Constraint::Length(form.height()),
                errors,
                Constraint::Min(0),
            ],
            EditWidget::External(_) => vec![Constraint::Min(3), errors],
        };
        let parts = Layout::vertical(constraints).split(inner);
        match &mut self.widget {
            EditWidget::Form(form) => form.render(frame, parts[0], focus, active, theme),
            EditWidget::External(editor) => {
                if active {
                    focus.set_area(EDITOR, parts[0]);
                }
                let draft = Pane::new("JSON5 draft")
                    .focused(active && focus.is_focused(EDITOR))
                    .render(frame, parts[0], theme);
                editor.render(frame, draft, theme);
            }
        }
        if let Some(error) = &self.error {
            frame.render_widget(
                Paragraph::new(theme.line(error, Role::Negative)).wrap(Wrap { trim: false }),
                parts[1],
            );
        }
    }
    fn footer(&self, focus: &Focus, theme: Theme) -> Footer<'static> {
        let mut status = theme.line(
            if self.saved && !self.is_dirty() {
                "Saved · "
            } else {
                "Draft only until saved · "
            },
            Role::Muted,
        );
        status.spans.extend(
            theme
                .hint_line(&[
                    (":w", "save"),
                    (":wq", "save and close"),
                    ("h", "parent / close"),
                ])
                .spans,
        );
        Footer::new(vec![
            theme.hint_line(match self.widget {
                EditWidget::Form(_)
                    if focus.context().mode == Mode::Insert && focus.is_focused(DESCRIPTION) =>
                {
                    &[
                        ("Enter", "newline"),
                        ("arrows", "move caret"),
                        ("Esc", "finish field"),
                    ]
                }
                EditWidget::Form(_)
                    if focus.context().mode == Mode::Insert && focus.is_focused(RECORD_TYPE) =>
                {
                    &[
                        ("j/k or arrows", "choose"),
                        ("Enter", "confirm"),
                        ("Esc", "cancel choice"),
                    ]
                }
                EditWidget::Form(_) if focus.is_focused(SAVE) => &[
                    ("Enter", "save"),
                    ("j/k", "controls"),
                    ("Tab", "next control"),
                ],
                EditWidget::Form(_) => &[
                    ("j/k", "controls"),
                    ("i / Enter", "edit"),
                    ("Tab", "next control"),
                    ("s", "save"),
                ],
                EditWidget::External(_) => &[
                    ("e / Enter", "open $EDITOR"),
                    ("j/k", "scroll"),
                    ("s", "save"),
                ],
            }),
            status,
        ])
    }
}
impl Playground {
    pub(super) fn editing(&self) -> Option<&EditSession> {
        match self.overlays.last() {
            Some(Overlay::Edit(edit)) => Some(edit),
            None => match &self.router.current().state.screen {
                Screen::Edit(edit) => Some(edit),
                _ => None,
            },
            _ => None,
        }
    }
    pub(super) fn editing_mut(&mut self) -> Option<&mut EditSession> {
        match self.overlays.last_mut() {
            Some(Overlay::Edit(edit)) => Some(edit),
            None => match &mut self.router.current_mut().state.screen {
                Screen::Edit(edit) => Some(edit),
                _ => None,
            },
            _ => None,
        }
    }
    pub(super) fn open_edit(&mut self, kind: EditKind, floating: bool) {
        let targets = self.edit_targets();
        if targets.len() > 1 {
            self.overlays.push(Overlay::Notice {
                title: "Bulk edit unavailable",
                message: format!("{} selected records.\n\nThis example edits one record at a time. Clear the selection or leave one record marked, then retry.\n\nNo records were changed.", targets.len()),
            });
            self.router
                .current_mut()
                .state
                .focus
                .push(
                    vec![Target::new(NOTICE, Kind::Preview)],
                    NOTICE,
                    Mode::Normal,
                )
                .unwrap();
            self.keys.reset();
            return;
        }
        let Some(id) = targets.first().copied() else {
            return;
        };
        if !floating && !self.overlays.is_empty() {
            return;
        }
        if self.context().mode == Mode::Visual {
            if let Some(rows) = self.rows_mut() {
                rows.commit_visual();
            }
            self.router.current_mut().state.focus.set_mode(Mode::Normal);
        }
        if floating {
            let edit = EditSession::new(&self.state.records[id], kind);
            let targets = edit.targets();
            let first = targets[0].id;
            self.router
                .current_mut()
                .state
                .focus
                .push(targets, first, Mode::Normal)
                .unwrap();
            self.overlays.push(Overlay::Edit(Box::new(edit)));
        } else {
            self.visit_route(DemoRoute::Edit {
                example: self.example,
                id,
                kind,
            });
        }
        self.keys.reset();
    }
    fn edit_targets(&self) -> Vec<usize> {
        match self.overlays.last() {
            Some(Overlay::Record { id, .. }) => vec![*id],
            None => match &self.router.current().state.screen {
                Screen::Examples => self.state.rows.action_targets(),
                Screen::Record { related, .. } if self.context().pane == RELATED => {
                    related.action_targets()
                }
                Screen::Record { id, .. } => vec![*id],
                Screen::Edit(_) => vec![],
            },
            _ => vec![],
        }
    }
    pub(super) fn move_field(&mut self, backwards: bool) {
        let target = match self.editing().map(|edit| &edit.widget) {
            Some(EditWidget::Form(form)) => form.adjacent_field(self.context().pane, backwards),
            _ => None,
        };
        if let Some(target) = target {
            self.router.current_mut().state.focus.focus(target);
        }
    }
    pub(super) fn request_close_edit(&mut self) {
        if self.editing().is_some_and(|edit| edit.is_dirty()) {
            self.overlays.push(Overlay::Discard);
            self.router
                .current_mut()
                .state
                .focus
                .push(
                    vec![Target::new(DISCARD, Kind::Preview)],
                    DISCARD,
                    Mode::Normal,
                )
                .unwrap();
            self.keys.reset();
        } else {
            self.finish_edit();
        }
    }
    pub(super) fn finish_edit(&mut self) {
        if let Some(edit) = self.editing() {
            let fresh = EditSession::new(&self.state.records[edit.id], edit.kind());
            *self.editing_mut().unwrap() = fresh;
        }
        if matches!(self.overlays.last(), Some(Overlay::Edit(_))) {
            self.close();
        } else {
            self.visit_parent();
        }
    }
    pub(super) fn launch_editor(&mut self) {
        let Some(edit) = self.editing_mut() else {
            return;
        };
        let EditWidget::External(editor) = &mut edit.widget else {
            return;
        };
        match editor.prepare() {
            Ok(command) => {
                edit.error = None;
                self.pending_editor = Some(command);
            }
            Err(error) => edit.error = Some(error.to_string()),
        }
    }
    pub(super) fn editor_finished(&mut self, result: io::Result<ExitStatus>) {
        let Some(edit) = self.editing_mut() else {
            return;
        };
        let EditWidget::External(editor) = &mut edit.widget else {
            return;
        };
        match editor.complete(result) {
            Ok(()) => {
                edit.readable = true;
                edit.error = edit.values().err().map(|e| e.message);
            }
            Err(error) => {
                edit.readable = false;
                edit.error = Some(error.to_string());
            }
        }
    }
    pub(super) fn save(&mut self, close: bool) {
        let Some(edit) = self.editing() else {
            return;
        };
        let id = edit.id;
        if Values::from(&self.state.records[id]) != edit.original {
            self.editing_mut().unwrap().error =
                Some("Record changed since this draft opened. Close and reopen it.".into());
            return;
        }
        let values = match edit.values() {
            Ok(values) => values,
            Err(error) => {
                self.editing_mut().unwrap().error = Some(error.message);
                self.router.current_mut().state.focus.focus(error.field);
                return;
            }
        };
        let saved_values = values.clone();
        let record = &mut self.state.records[id];
        record.name = values.name;
        record.pages = values.pages;
        record.description = values.description;
        record.kind = RECORD_TYPES
            .into_iter()
            .find(|value| *value == values.kind)
            .unwrap();
        let edit = self.editing_mut().unwrap();
        match &mut edit.widget {
            EditWidget::Form(form) => form.mark_saved(),
            EditWidget::External(editor) => editor.mark_saved(),
        }
        edit.original = saved_values;
        edit.error = None;
        edit.saved = true;
        if close {
            self.finish_edit();
        }
        self.rebuild();
        for page in self
            .router
            .screens_mut()
            .filter(|page| page.route().example() == self.example)
        {
            page.state.refresh_records(&self.state.records, self.theme);
        }
    }
    pub(super) fn edit_form(&mut self) -> Option<&mut Form> {
        match &mut self.editing_mut()?.widget {
            EditWidget::Form(form) => Some(form),
            _ => None,
        }
    }
    pub(super) fn begin_form_input(&mut self) {
        let id = self.context().pane;
        if let Some(form) = self.edit_form() {
            form.begin_edit(id);
        }
        self.router.current_mut().state.focus.set_mode(Mode::Insert);
    }
    pub(super) fn cancel_form_input(&mut self) {
        let id = self.context().pane;
        if let Some(form) = self.edit_form() {
            form.cancel_edit(id);
        }
    }
    pub(super) fn accept_edit(&mut self) {
        if self.context().pane == SAVE {
            self.save(false);
            return;
        }
        match self.editing().map(|edit| edit.kind()) {
            Some(EditKind::External) => self.launch_editor(),
            Some(EditKind::Form) => {
                if self.context().mode == Mode::Insert {
                    let id = self.context().pane;
                    if !self.edit_form().unwrap().accept(id) {
                        self.router.current_mut().state.focus.set_mode(Mode::Normal);
                    }
                } else {
                    self.begin_form_input();
                }
            }
            None => {}
        }
    }
    pub(super) fn scroll_edit(&mut self, action: Action, count: usize) {
        if let Some(EditSession {
            widget: EditWidget::External(editor),
            ..
        }) = self.editing_mut()
        {
            let count = count.min(i16::MAX as usize) as i32;
            editor.scroll(if action == Action::Up { -count } else { count });
        }
    }
    pub(super) fn take_editor_command(&mut self) -> Option<Command> {
        self.pending_editor.take()
    }
}
