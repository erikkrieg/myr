use super::*;
use crate::{
    Widget,
    focus::{Context as InputContext, Kind},
    form::FormSettings,
    keys::{CommandScope, Keymap},
    widget::{Event, Outcome as WidgetOutcome, View},
};

impl PeriodPicker {
    fn widget_outcome(result: Outcome) -> WidgetOutcome<Outcome> {
        match result {
            Outcome::Pending => WidgetOutcome::Handled,
            result => WidgetOutcome::Message(result),
        }
    }
    fn form_outcome(&self, result: WidgetOutcome<Action>) -> WidgetOutcome<Outcome> {
        match result {
            WidgetOutcome::Message(Action::Save) => Self::widget_outcome(self.apply(false)),
            WidgetOutcome::Message(Action::SaveClose | Action::Custom("submit")) => {
                Self::widget_outcome(self.apply(true))
            }
            WidgetOutcome::Handled => WidgetOutcome::Handled,
            _ => WidgetOutcome::Ignored,
        }
    }
    fn help_action(&mut self, action: Action, count: usize) -> WidgetOutcome<Outcome> {
        match action {
            Action::Escape | Action::Accept if self.help_filter.is_some() => {
                let filter = self.help_filter.take().unwrap();
                if action == Action::Escape {
                    let (query, offset) = filter.cancel();
                    let help = self.help.as_mut().unwrap();
                    help.set_query(query);
                    help.restore_offset(offset);
                }
            }
            Action::Help | Action::Escape => self.help = None,
            Action::Filter if self.help_filter.is_none() => {
                let help = self.help.as_ref().unwrap();
                self.help_filter = Some(FilterSession::new(help.query(), help.offset()));
            }
            action => {
                let help = self.help.as_mut().unwrap();
                let Some(motion) = crate::widget::motion(action, count, help.page_height()) else {
                    return WidgetOutcome::Ignored;
                };
                help.move_view(motion);
            }
        }
        WidgetOutcome::Handled
    }
}
impl Widget for PeriodPicker {
    type Settings = FormSettings;
    type Message = Outcome;

    fn configure(&mut self, settings: &FormSettings) {
        self.form.configure(settings);
    }
    fn context(&self, pane: PaneId) -> Option<InputContext> {
        if self.help.is_some() {
            Some(InputContext {
                pane,
                kind: Kind::List,
                mode: self.mode(),
            })
        } else {
            self.form.context(pane)
        }
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if self.help.is_some() {
            let mut bindings: Vec<_> = Keymap::standard()
                .into_iter()
                .filter(|b| b.kind == Some(Kind::Rows))
                .filter(|b| {
                    matches!(
                        b.action,
                        Action::Up
                            | Action::Down
                            | Action::First
                            | Action::Last
                            | Action::HalfUp
                            | Action::HalfDown
                            | Action::Filter
                    )
                })
                .map(|b| b.kind(Kind::List).pane(pane).modes(&[Mode::Normal]))
                .collect();
            bindings.extend(
                [
                    Binding::new(
                        vec![Key::code(KeyCode::Esc)],
                        Action::Escape,
                        "Cancel filter / close help",
                    )
                    .modes(&[Mode::Normal, Mode::Filter]),
                    Binding::new(
                        vec![Key::code(KeyCode::Enter)],
                        Action::Accept,
                        "Keep filter",
                    )
                    .modes(&[Mode::Filter]),
                    Binding::new(vec![Key::char('?')], Action::Help, "Close help"),
                ]
                .map(|b| b.pane(pane).command_scope(CommandScope::Pane)),
            );
            return bindings;
        }
        let mut bindings = Widget::bindings(&self.form, pane);
        if self.mode() != Mode::Command && !self.choices.is_empty() {
            bindings.extend(
                [
                    Binding::new(
                        vec![Key::ctrl('j')],
                        Action::Custom("next-preset"),
                        "Open / next preset",
                    ),
                    Binding::new(
                        vec![Key::ctrl('k')],
                        Action::Custom("previous-preset"),
                        "Open / previous preset",
                    ),
                ]
                .map(|b| {
                    b.pane(pane)
                        .modes(&[Mode::Normal, Mode::Insert])
                        .command_scope(CommandScope::Pane)
                }),
            );
        }
        for binding in &mut bindings {
            if binding.action == Action::Custom("submit")
                || (binding.action == Action::Accept
                    && self.form.focus.context().pane == EXPRESSION
                    && self.mode() == Mode::Insert)
            {
                binding.label = "Apply period".into();
            }
        }
        bindings
    }
    fn commands(&self) -> Vec<crate::commands::Command> {
        if self.help.is_some() {
            vec![]
        } else {
            self.form.commands()
        }
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.render_content(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> WidgetOutcome<Outcome> {
        match event {
            Event::Key(key) if key.kind == crossterm::event::KeyEventKind::Release => {
                WidgetOutcome::Ignored
            }
            Event::Key(key) => Self::widget_outcome(self.key(key)),
            Event::Mouse(mouse) => Self::widget_outcome(self.mouse(mouse)),
            Event::Paste(text) => {
                self.paste(&text);
                WidgetOutcome::Handled
            }
            Event::Action(action, count) => {
                if self.help.is_some() {
                    return self.help_action(action, count);
                }
                match action {
                    Action::Escape if self.mode() == Mode::Normal => {
                        return WidgetOutcome::Message(Outcome::Cancel);
                    }
                    Action::Help if self.mode() == Mode::Normal => {
                        self.open_help();
                        return WidgetOutcome::Handled;
                    }
                    Action::Accept
                        if self.mode() == Mode::Insert
                            && self.form.focus.context().pane == EXPRESSION =>
                    {
                        return Self::widget_outcome(self.apply(true));
                    }
                    Action::Custom("next-preset" | "previous-preset")
                        if self.mode() != Mode::Command && !self.choices.is_empty() =>
                    {
                        let (expression, preset) = self.before();
                        self.move_preset(action == Action::Custom("previous-preset"));
                        self.update(&expression, &preset);
                        return WidgetOutcome::Handled;
                    }
                    _ => (),
                }
                let (expression, preset) = self.before();
                let result = self.form.event(Event::Action(action, count), now);
                self.update(&expression, &preset);
                self.form_outcome(result)
            }
            _ => WidgetOutcome::Ignored,
        }
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.form.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> WidgetOutcome<Outcome> {
        let (expression, preset) = self.before();
        let result = self.form.editor_finished(result);
        self.update(&expression, &preset);
        self.form_outcome(result)
    }
}
