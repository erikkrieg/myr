use super::{Form, Step, Submission, SubmissionError, SubmissionMode};
use crate::{
    focus::{Focus, Kind, Mode, PaneId},
    keys::{
        Action, Binding, BindingGroup, CommandScope, Dispatch, Key, Keymap, KeymapOptions, Keys,
    },
    theme::Theme,
};
use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use std::time::Instant;

/// Optional form controller. Validation, saving and navigation belong to the host.
pub struct FormSession {
    /// The current draft. Call `form.mark_saved()` after the host saves these values.
    pub form: Form,
    editor: super::editor::FormEditor,
    /// Focus and input mode for the form’s fields and buttons.
    pub focus: Focus,
    keymap: Keymap,
    keys: Keys,
    submit: PaneId,
    host_commands: bool,
    commands: Option<Box<super::commands::FormCommands>>,
}
impl FormSession {
    /// Take ownership of a draft and start in Normal mode on its first field.
    ///
    /// Pass the ID and hotkey of the button installed by [`Form::with_submit`].
    /// The hotkey submits immediately unless the button was configured with
    /// [`focus_on_shortcut`](crate::button::Button::focus_on_shortcut).
    ///
    /// A submit message asks the host to [prepare the draft](Self::prepare_submission),
    /// validate it and save it. Keep this session until the host accepts or discards
    /// the draft. Call [`Self::open`] after configuration to honor editor-on-open.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic if the target is absent, focus cannot be initialized,
    /// or bindings conflict. For example, `j` already moves to the next field.
    ///
    /// # Examples
    ///
    /// ```
    /// use myr::{button::Button, focus::PaneId, form::{Field, Form, FormSession},
    ///           keys::Action, widget::Outcome};
    ///
    /// let title = PaneId("title");
    /// let save = PaneId("save");
    /// let draft = || Form::new(vec![Field::new(title, "Title", "Notes")]);
    /// assert!(FormSession::new(draft()?, save, 's').is_err());
    /// let conflict = draft()?.with_submit(Button::new(save, "join", 'j')?)?;
    /// assert!(FormSession::new(conflict, save, 'j').is_err());
    ///
    /// let form = draft()?.with_submit(Button::new(save, "save", 's')?)?;
    /// let mut session = FormSession::new(form, save, 's')?;
    /// assert_eq!(session.focus.context().pane, title);
    /// session.form.set_value(title, "Outline")?;
    /// session.focus.focus(save);
    /// assert_eq!(session.action(Action::Accept, 1), Outcome::Message(myr::form::SUBMIT));
    /// assert!(session.is_dirty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn new(form: Form, submit: PaneId, hotkey: char) -> Result<Self, String> {
        Self::with_options(form, submit, hotkey, KeymapOptions::default())
    }
    /// Creates a session like `FormSession::new` with explicit keymap options.
    /// Pass the submit button’s ID and the key to bind for submission. Returns an
    /// error if the ID is absent, focus setup fails, or the bindings conflict.
    pub fn with_options(
        form: Form,
        submit: PaneId,
        hotkey: char,
        options: KeymapOptions,
    ) -> Result<Self, String> {
        let Some(button) = form.submit.as_ref().filter(|b| b.target().id == submit) else {
            return Err("Submit button missing from form".into());
        };
        let (shortcut, label) = if button.focus_on_shortcut {
            (super::FOCUS_SUBMIT, "Focus submit button")
        } else {
            (super::SUBMIT, "Review and save")
        };
        let targets = form.targets();
        let focus = Focus::new(targets.clone(), targets[0].id)?;
        let (navigation, mut bindings): (Vec<_>, Vec<_>) = Keymap::standard()
            .into_iter()
            .partition(|binding| matches!(binding.action, Action::Accept | Action::Parent));
        for binding in &mut bindings {
            match binding.action {
                Action::FocusNext => binding.label = "Next field".into(),
                Action::FocusPrevious => binding.label = "Previous field".into(),
                _ => {}
            }
        }
        for target in &targets {
            let adjustable = form.adjustable(target.id);
            for mut binding in navigation
                .iter()
                .filter(|binding| binding.kind.is_none_or(|kind| kind == target.kind))
                .filter(|binding| !adjustable || !binding.is_hl_navigation())
                .filter(|binding| {
                    target.kind != Kind::Button
                        || binding.action != Action::Accept
                        || binding.keys == [Key::code(KeyCode::Enter)]
                })
                .cloned()
            {
                binding.pane = Some(target.id);
                if binding.action == Action::Accept
                    && let Some((action, label)) = form.activation(target.id)
                {
                    let mut activation = binding.clone();
                    activation.action = action;
                    activation.label = label.to_owned().into();
                    activation.command_name = None;
                    activation.modes = vec![Mode::Normal];
                    bindings.push(activation);
                    binding.modes.retain(|mode| *mode != Mode::Normal);
                }
                if !binding.modes.is_empty() {
                    bindings.push(binding);
                }
            }
            if adjustable {
                for (key, arrow, action, label) in [
                    ('h', KeyCode::Left, Action::Left, "Previous value"),
                    ('l', KeyCode::Right, Action::Right, "Next value"),
                ] {
                    for key in [Key::char(key), Key::code(arrow)] {
                        bindings.push(
                            Binding::new(vec![key], action, label)
                                .pane(target.id)
                                .kind(Kind::Input)
                                .command_scope(CommandScope::Pane)
                                .group(BindingGroup::Editing),
                        );
                    }
                }
            }
        }
        let ids = targets.iter().map(|t| t.id).collect::<Vec<_>>();
        bindings.extend(super::bindings(&ids));
        for target in &targets {
            bindings.push(
                Binding::new(vec![Key::char(hotkey)], shortcut, label)
                    .pane(target.id)
                    .kind(target.kind)
                    .command_scope(CommandScope::Pane)
                    .group(BindingGroup::Editing),
            );
        }
        Ok(Self {
            form,
            editor: Default::default(),
            focus,
            keymap: Keymap::with_options(bindings, options)?,
            keys: Keys::default(),
            submit,
            host_commands: false,
            commands: None,
        })
    }
    /// Delegate command presentation to the host. Composed input discovers form
    /// commands automatically. The host supplies its own application commands.
    pub fn with_host_commands(mut self) -> Self {
        self.use_host_commands();
        self
    }
    pub(crate) fn use_host_commands(&mut self) {
        self.host_commands = true;
    }
    /// Apply the configured entry behavior after the app supplies the form's draft.
    pub fn open(&mut self) {
        self.open_draft(false);
    }
    /// Start typing in the first field, even when reopening a retained draft.
    /// As with [`Self::open`], a configured external editor takes precedence.
    pub fn open_new(&mut self) {
        self.form.cancel_edit(self.focus.context().pane);
        self.focus.focus(self.form.fields[0].id);
        self.focus.set_mode(Mode::Normal);
        self.open_draft(true);
    }
    fn open_draft(&mut self, insert: bool) {
        if self.editor.settings.editor_enabled
            && self.editor.settings.open == super::FormOpen::Editor
        {
            self.edit();
        } else if insert {
            self.action(Action::Insert, 1);
        }
    }
    /// Includes retained external-editor work that has not become valid form fields.
    pub fn is_dirty(&self) -> bool {
        self.form.is_dirty() || self.has_editor_draft()
    }
    /// Whether external-editor work remains. Use `prepare_submission` before saving.
    pub fn has_editor_draft(&self) -> bool {
        self.editor.has_draft()
    }
    /// Snapshot field values after checking that external-editor work is resolved.
    ///
    /// `All` includes unchanged defaults and rejects unresolved mixed fields.
    /// `Changes` omits untouched fields, including mixed values, but preserves explicit clears.
    /// Selects contribute their accepted value, not an unconfirmed highlighted choice.
    /// Preparation does not validate domain rules, perform I/O, change focus, or mark the form saved.
    /// Call `form.mark_saved()` only after successfully persisting the current draft.
    ///
    /// ```
    /// use myr::{button::Button, focus::PaneId, form::{Field, Form, FormSession, SubmissionMode}};
    /// let title = PaneId("title");
    /// let save = PaneId("save");
    /// let form = Form::new(vec![Field::new(title, "Title", "New task")])?
    ///     .with_submit(Button::new(save, "save", 's')?)?;
    /// let session = FormSession::new(form, save, 's')?;
    /// assert!(session.prepare_submission(SubmissionMode::Changes)?.is_empty());
    /// let submission = session.prepare_submission(SubmissionMode::All)?;
    /// assert_eq!(submission.values().collect::<Vec<_>>(), [(title, "New task")]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn prepare_submission(&self, mode: SubmissionMode) -> Result<Submission, SubmissionError> {
        self.submission_readiness()?;
        let mut values = Vec::new();
        for field in &self.form.fields {
            if mode == SubmissionMode::All && field.unresolved() {
                return Err(SubmissionError::MixedField(field.id));
            }
            if mode == SubmissionMode::All || field.changed() {
                values.push((field.id, field.input.value().to_owned()));
            }
        }
        Ok(Submission { values })
    }
    fn submission_readiness(&self) -> Result<(), SubmissionError> {
        if self.editor.active {
            Err(SubmissionError::EditorActive)
        } else if self.has_editor_draft() {
            Err(SubmissionError::EditorDraftPending)
        } else {
            Ok(())
        }
    }
    /// Borrows the current diagnostic from preparing, running, or applying an
    /// external edit. Check `has_editor_draft` for work retained after an error.
    pub fn editor_error(&self) -> Option<&str> {
        self.editor.error.as_deref()
    }
    /// Open the current draft with `$EDITOR`, retaining malformed edits for retry.
    pub fn edit(&mut self) {
        match crate::editor::environment() {
            Ok(command) => self.edit_with(&command),
            Err(error) => self.editor.error = Some(error.to_string()),
        }
    }
    /// Requests an external JSON edit with `command`, reusing any retained draft.
    /// The draft path replaces `{file}` in the arguments or is appended to them.
    ///
    /// This cancels any pending choice in the focused field before requesting the
    /// editor. `editor_error` reports disabled editing, an active editor, or setup failure.
    pub fn edit_with(&mut self, command: &str) {
        self.form.cancel_edit(self.focus.context().pane);
        self.focus.set_mode(Mode::Normal);
        if let Err(error) = self.editor.begin(&self.form, command) {
            self.editor.error = Some(error.to_string());
        }
    }
    /// Returns `Mode::Command` while the local command prompt is open and the
    /// focused control’s mode otherwise.
    pub fn mode(&self) -> Mode {
        if self.commands.is_some() {
            Mode::Command
        } else {
            self.focus.context().mode
        }
    }
    /// Borrows the session’s key bindings for the focused control and its mode.
    /// Use `Widget::bindings` for pane bindings including the optional editor shortcut.
    pub fn bindings(&self) -> Vec<&Binding> {
        self.keymap.active(self.focus.context()).collect()
    }
    fn finish_command(&mut self, action: Action) -> crate::widget::Outcome<Action> {
        use crate::widget::Outcome;
        self.commands = None;
        match action {
            Action::Escape => Outcome::Handled,
            Action::QUIT => Outcome::Message(action),
            _ => self.action(action, 1),
        }
    }
    /// Processes a key using `now` as the event time for key sequences. Returns
    /// an action for the host, or `None` for local edits, pending keys, or ignored input.
    /// The local prompt returns [`Action::QUIT`] for `:q` and `:quit` without saving.
    pub fn key(&mut self, key: KeyEvent, now: Instant) -> Option<Action> {
        if self.editor.active || key.kind == crossterm::event::KeyEventKind::Release {
            return None;
        }
        if let Some(commands) = &mut self.commands {
            let action = commands.key(key)?;
            return self.finish_command(action).message();
        }
        let context = self.focus.context();
        if context.mode == Mode::Insert {
            let action = match key.code {
                KeyCode::Esc => Action::Escape,
                KeyCode::Enter => Action::Accept,
                KeyCode::Tab => Action::FocusNext,
                KeyCode::BackTab => Action::FocusPrevious,
                _ => {
                    self.form.edit(context.pane, key);
                    return None;
                }
            };
            return self.action(action, 1).message();
        }
        if context.mode == Mode::Normal
            && key.code == KeyCode::Char('e')
            && key.modifiers.is_empty()
            && self.editor.settings.editor_enabled
        {
            self.edit();
            return None;
        }
        match self.keys.feed(&self.keymap, context, key, now) {
            Dispatch::Action(action, count) => match self.action(action, count.unwrap_or(1)) {
                crate::widget::Outcome::Ignored => Some(action),
                result => result.message(),
            },
            _ => None,
        }
    }
    fn field_activation(&mut self, intent: Action) -> crate::widget::Outcome<Action> {
        match intent {
            crate::form::SUBMIT => self.action(intent, 1),
            _ => crate::widget::Outcome::Message(intent),
        }
    }
    fn start_editing(&mut self, id: PaneId) {
        self.form.begin_session_edit(id, false);
        self.focus.set_mode(Mode::Insert);
    }
    fn tab(&mut self, backwards: bool) {
        let current = self.focus.context();
        let Some(next) = self.form.cycle_field(current.pane, backwards) else {
            return;
        };
        if self.focus.tab_to_control(next) && current.mode == Mode::Insert {
            self.form.accept_selection(current.pane);
            self.form.begin_session_edit(next, true);
        }
    }
    /// Handle resolved actions without synthesizing keyboard events.
    pub fn action(&mut self, action: Action, count: usize) -> crate::widget::Outcome<Action> {
        use crate::widget::Outcome;
        if self.editor.active {
            return Outcome::Handled;
        }
        if matches!(
            action,
            Action::Save | Action::SaveClose | crate::form::SUBMIT
        ) && self.submission_readiness().is_err()
        {
            return Outcome::Handled;
        }
        if action == crate::form::EDIT && self.editor.settings.editor_enabled {
            self.edit();
            return Outcome::Handled;
        }
        if action == crate::form::DISCARD_EDIT && self.editor.has_draft() {
            self.editor.discard();
            return Outcome::Handled;
        }
        if let Some(commands) = &mut self.commands {
            let outcome = commands.action(action);
            if let Outcome::Message(message) = outcome {
                return self.finish_command(message);
            }
            return outcome;
        }
        let context = self.focus.context();
        match action {
            Action::FocusNext | Action::FocusPrevious => {
                self.tab(action == Action::FocusPrevious);
                return Outcome::Handled;
            }
            Action::Accept if context.pane == self.submit => return self.action(super::SUBMIT, 1),
            Action::Accept if self.form.is_cancel(context.pane) => {
                return Outcome::Message(Action::Escape);
            }
            Action::Insert if context.kind == Kind::Button => return Outcome::Handled,
            super::SUBMIT => return Outcome::Message(action),
            _ => {}
        }
        if context.mode == Mode::Insert {
            match action {
                Action::Accept => {
                    if !self.form.accept(context.pane) {
                        self.focus.set_mode(Mode::Normal);
                    }
                }
                Action::Escape | Action::NormalMode => {
                    self.form.cancel_edit(context.pane);
                    self.focus.set_mode(Mode::Normal);
                }
                Action::Save | Action::SaveClose => return Outcome::Message(action),
                _ => return Outcome::Ignored,
            }
            return Outcome::Handled;
        }
        match action {
            Action::Escape if self.form.cancel.is_some() => {
                return Outcome::Message(Action::Escape);
            }
            Action::Left | Action::Right if self.form.adjustable(context.pane) => {
                let step = if action == Action::Left {
                    Step::Previous
                } else {
                    Step::Next
                };
                for _ in 0..count {
                    if !self.form.adjust(context.pane, step) {
                        break;
                    }
                }
            }
            crate::form::CLEAR_FIELD if self.form.can_clear(context.pane) => {
                let _ = self.form.set_value(context.pane, "");
            }
            crate::form::RESET_FIELD => {
                self.form.reset_field(context.pane);
            }
            super::FOCUS_SUBMIT => {
                self.focus.focus(self.submit);
            }
            Action::Accept | Action::Insert => {
                if action == Action::Accept
                    && let Some((intent, _)) = self.form.activation(context.pane)
                {
                    return self.field_activation(intent);
                }
                self.start_editing(context.pane);
            }
            Action::NextField | Action::Down | Action::PreviousField | Action::Up => {
                for _ in 0..count {
                    if let Some(next) = self.form.adjacent_field(
                        self.focus.context().pane,
                        matches!(action, Action::PreviousField | Action::Up),
                    ) {
                        self.focus.focus(next);
                    } else {
                        break;
                    }
                }
            }
            Action::Commands if !self.host_commands => {
                self.commands = Some(Box::new(super::commands::FormCommands::new(
                    crate::Widget::commands(self),
                )));
            }
            Action::Save | Action::SaveClose => {
                return Outcome::Message(action);
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }
    /// Pastes into the local command prompt. In Insert mode, pastes into the
    /// focused text field or text area. Ignores pastes during an external edit.
    pub fn paste(&mut self, text: &str) {
        if self.editor.active {
            return;
        }
        if let Some(commands) = &mut self.commands {
            commands.paste(text);
        } else if self.focus.context().mode == Mode::Insert {
            self.form.insert(self.focus.context().pane, text);
        }
    }
    /// Handles clicks and scrolling using screen coordinates from the last render.
    /// Returns an action when a click requests host work, such as submission.
    pub fn mouse(&mut self, event: MouseEvent) -> Option<Action> {
        if self.editor.active {
            return None;
        }
        if let Some(commands) = &mut self.commands {
            let action = commands.mouse(event)?;
            return self.finish_command(action).message();
        }
        let pos = Position::new(event.column, event.row);
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(target) = self.focus.target_at(pos) {
                    if self.mode() == Mode::Normal
                        && self.focus.is_focused(target)
                        && let Some(step) = self.form.step_at(target, pos)
                    {
                        self.form.adjust(target, step);
                        return None;
                    }
                    let value_hit = self.form.value_at(pos) == Some(target);
                    if self.mode() == Mode::Normal
                        && value_hit
                        && let Some((action, _)) = self.form.activation(target)
                    {
                        self.form.cancel_edit(self.focus.context().pane);
                        self.focus.focus(target);
                        self.focus.set_mode(Mode::Normal);
                        return self.field_activation(action).message();
                    }
                    let chosen = self.form.choose_at(target, pos);
                    self.form.cancel_edit(self.focus.context().pane);
                    self.focus.focus(target);
                    self.focus.set_mode(Mode::Normal);
                    if !chosen
                        && (matches!(
                            self.form.field_mut(target),
                            Some(super::FieldInput::Select(_))
                        ) || value_hit && self.form.adjustable(target))
                    {
                        self.start_editing(target);
                    }
                    if self.focus.context().kind == Kind::Button {
                        return self.action(Action::Accept, 1).message();
                    }
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                self.form.scroll_at(
                    pos,
                    if event.kind == MouseEventKind::ScrollUp {
                        -3
                    } else {
                        3
                    },
                );
            }
            _ => (),
        }
        None
    }
    /// Render without pane chrome, reserving a row for local command input when possible.
    /// Use `Widget::render` with a pane's `View` to place input on its border instead.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, active: bool, theme: Theme) {
        self.render_with_feedback(
            frame,
            crate::widget::View {
                area,
                outer: area,
                focused: active,
                bordered: false,
                theme,
            },
            "",
            None,
        );
    }
    /// Draw the form with optional guidance below its controls. A validation or
    /// external-editor error replaces the hint. Hints only appear when the whole
    /// form fits. Errors can displace other fields but keep the active control.
    pub fn render_with_feedback(
        &mut self,
        frame: &mut Frame,
        view: crate::widget::View,
        hint: &str,
        error: Option<&str>,
    ) {
        let theme = view.theme;
        let mut area = view.area.intersection(frame.area());
        if !view.bordered && !self.host_commands && area.height > 1 {
            area.height -= 1;
        }
        let area = self.render_feedback(frame, area, theme, hint, error);
        self.focus.clear_areas();
        self.form.render(
            frame,
            area,
            &mut self.focus,
            view.focused && self.commands.is_none(),
            theme,
        );
        if let Some(commands) = &mut self.commands {
            commands.render(frame, view);
        }
    }
}

impl crate::Widget for FormSession {
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(crate::focus::Context {
            pane,
            kind: self.focus.context().kind,
            mode: self.mode(),
        })
    }
    type Settings = super::FormSettings;
    type Message = Action;
    fn render(&mut self, frame: &mut Frame, view: crate::widget::View) {
        self.render_with_feedback(frame, view, "", None);
    }
    fn event(
        &mut self,
        event: crate::widget::Event,
        now: Instant,
    ) -> crate::widget::Outcome<Action> {
        use crate::widget::{Event, Outcome};
        if self.editor.active {
            return Outcome::Handled;
        }
        let message = match event {
            Event::Key(key) => self.key(key, now),
            Event::Mouse(mouse) => self.mouse(mouse),
            Event::Paste(text) => {
                self.paste(&text);
                None
            }
            Event::Action(action, count) => return self.action(action, count),
            _ => return Outcome::Ignored,
        };
        message.map(Outcome::Message).unwrap_or(Outcome::Handled)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings: Vec<_> = self
            .bindings()
            .into_iter()
            .cloned()
            .map(|mut binding| {
                binding.pane = Some(pane);
                binding
            })
            .collect();
        if self.editor.settings.editor_enabled && self.mode() == Mode::Normal {
            bindings.push(
                Binding::new(vec![Key::char('e')], crate::form::EDIT, "Edit form as JSON")
                    .command("edit")
                    .pane(pane)
                    .command_scope(CommandScope::Pane),
            );
        }
        bindings
    }
    fn commands(&self) -> Vec<crate::commands::Command> {
        let mut commands = super::commands().to_vec();
        if self.mode() == Mode::Normal && self.focus.context().kind == Kind::Input {
            if self.form.can_clear(self.focus.context().pane) {
                commands.push(crate::commands::Command::new(
                    "clear",
                    "Clear this field",
                    crate::form::CLEAR_FIELD,
                ));
            }
            commands.push(crate::commands::Command::new(
                "resetField",
                "Restore this field's opening value",
                crate::form::RESET_FIELD,
            ));
        }
        if self.editor.settings.editor_enabled {
            commands.push(crate::commands::Command::new(
                "edit",
                "Edit form as JSON",
                crate::form::EDIT,
            ));
        }
        if self.editor.has_draft() {
            commands.push(
                crate::commands::Command::new(
                    "discardEdit",
                    "Discard editor draft",
                    crate::form::DISCARD_EDIT,
                )
                .require_exact_name(),
            );
        }
        commands
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.editor.take_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> crate::widget::Outcome<Action> {
        self.editor.finish(&mut self.form, result);
        crate::widget::Outcome::Handled
    }
    fn configure(&mut self, settings: &Self::Settings) {
        self.editor.settings = *settings;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        button::Button,
        form::{Field, SelectInput, SelectOption},
    };
    use crossterm::event::KeyModifiers;
    #[test]
    fn field_motion_does_not_edit_text_and_submission_remains_explicit() {
        let name = PaneId("name");
        let kind = PaneId("kind");
        let save = PaneId("save");
        let mut session = FormSession::new(
            Form::new(vec![
                Field::new(name, "Name", ""),
                Field::select(
                    kind,
                    "Kind",
                    SelectInput::new(
                        vec![
                            SelectOption::new("a", "Alpha"),
                            SelectOption::new("b", "Beta"),
                        ],
                        "a",
                    )
                    .unwrap(),
                ),
            ])
            .unwrap()
            .with_submit(Button::new(save, "save", 's').unwrap())
            .unwrap(),
            save,
            's',
        )
        .unwrap();
        let key =
            |s: &mut FormSession, c| s.key(KeyEvent::new(c, KeyModifiers::NONE), Instant::now());
        key(&mut session, KeyCode::Char('i'));
        key(&mut session, KeyCode::Char('j'));
        key(&mut session, KeyCode::Esc);
        assert_eq!(session.form.value(name), Some("j"));
        key(&mut session, KeyCode::Char('j'));
        assert_eq!(session.focus.context().pane, kind);
        key(&mut session, KeyCode::Enter);
        key(&mut session, KeyCode::Down);
        key(&mut session, KeyCode::Esc);
        assert_eq!(session.form.value(kind), Some("a"));
        key(&mut session, KeyCode::Char('j'));
        assert_eq!(session.focus.context().pane, save);
        assert_eq!(key(&mut session, KeyCode::Enter), Some(crate::form::SUBMIT));
        assert!(session.form.is_dirty());
        key(&mut session, KeyCode::Char(':'));
        assert_eq!(session.mode(), Mode::Command);
        session.paste("w");
        assert_eq!(key(&mut session, KeyCode::Enter), Some(Action::Save));
        assert!(
            session.form.is_dirty(),
            "The host must acknowledge a successful save"
        );
        key(&mut session, KeyCode::Char(':'));
        session.paste("wq");
        assert_eq!(key(&mut session, KeyCode::Enter), Some(Action::SaveClose));
        key(&mut session, KeyCode::Char(':'));
        session.paste("unknown");
        assert_eq!(key(&mut session, KeyCode::Enter), None);
        assert_eq!(session.mode(), Mode::Command);
        assert_eq!(key(&mut session, KeyCode::Esc), None);
        assert_eq!(session.mode(), Mode::Normal);
        session = session.with_host_commands();
        assert_eq!(
            key(&mut session, KeyCode::Char(':')),
            Some(Action::Commands)
        );
    }
}
