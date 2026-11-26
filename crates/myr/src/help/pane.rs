use super::Help;
use crate::{
    Widget,
    focus::{Kind, Mode, PaneId},
    input::TextInput,
    input_area::{InputArea, InputPlacement, InputScope},
    interaction::FilterSession,
    keys::{Action, Binding},
    layout::{Error, Options, PanePatch, PaneSettings, PaneSpec, WidgetSettings},
    pane::Presentation,
    theme::Theme,
    widget::{Draw, Event, Outcome, View},
};
use ratatui::{
    Frame,
    layout::{Rect, Size},
    text::Line,
};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct HelpSettings {
    pub filter_enabled: bool,
    pub input: InputPlacement,
}
impl Default for HelpSettings {
    fn default() -> Self {
        Self {
            filter_enabled: true,
            input: InputPlacement::bottom_border(),
        }
    }
}
impl HelpSettings {
    pub fn registration() -> WidgetSettings {
        WidgetSettings::new(
            Options::object([
                (
                    "filter",
                    Options::object([("enable", true.into()), ("location", "pane".into())]),
                ),
                ("input", "bottomBorder".into()),
            ]),
            |values| {
                values.only(&["filter", "input"])?;
                let filter = values.get("filter")?;
                filter.only(&["enable", "location"])?;
                Ok(Self {
                    filter_enabled: filter.get("enable")?.boolean()?.value,
                    input: InputPlacement {
                        scope: filter
                            .get("location")?
                            .choice(&[("pane", InputScope::Pane), ("screen", InputScope::Screen)])?
                            .value,
                        presentation: crate::input_area::input_presentation(values.get("input")?)?,
                    },
                })
            },
        )
    }
}

/// Interactive help supplied with an application-owned snapshot of available bindings.
pub struct HelpPane {
    help: Help,
    filter: Option<FilterSession<usize>>,
    settings: HelpSettings,
}
impl HelpPane {
    pub fn new(help: Help) -> Self {
        Self {
            help,
            filter: None,
            settings: HelpSettings::default(),
        }
    }
    pub fn spec(name: impl Into<String>, id: PaneId) -> PaneSpec {
        PaneSpec {
            name: name.into().into(),
            id,
            kind: Kind::List,
            minimum: Size::new(16, 4),
            widget: HelpSettings::registration(),
            defaults: PanePatch {
                title: Some("Contextual help".to_owned().into()),
                ..PanePatch::default()
            },
        }
    }
    pub fn update(&mut self, mut help: Help) {
        help.set_query(self.help.query().into());
        help.restore_offset(self.help.offset());
        self.help = help;
    }
    pub fn query(&self) -> &str {
        self.help.query()
    }
    pub fn offset(&self) -> usize {
        self.help.offset()
    }
    pub fn lines(&self, theme: Theme, width: u16) -> Vec<Line<'static>> {
        self.help.lines(theme, width)
    }
    pub fn mode(&self) -> Mode {
        if self.filter.is_some() {
            Mode::Filter
        } else {
            Mode::Normal
        }
    }
    pub fn filter_input(&self) -> Option<&TextInput> {
        self.filter.as_ref().map(|f| &f.input)
    }
    pub fn input_placement(&self) -> InputPlacement {
        self.settings.input
    }
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.help.scroll(amount)
    }
    pub fn controls(&self, theme: Theme) -> Option<Line<'static>> {
        self.settings.filter_enabled.then(|| {
            theme.hint_line(&[(
                "/",
                &format!(
                    "Filter: {}",
                    if self.query().is_empty() {
                        "—"
                    } else {
                        self.query()
                    }
                ),
            )])
        })
    }
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        settings: &PaneSettings,
        presentation: Presentation,
    ) -> Result<(), Error> {
        settings.widget.configure(self)?;
        let mut pane = presentation.pane(settings);
        pane.controls = self.controls(presentation.theme);
        pane.with_widget(Draw(|frame: &mut Frame, mut view: View| {
            view.focused = presentation.active;
            self.render_content(frame, view, presentation.screen);
        }))
        .draw(frame, presentation.area, presentation.theme);
        Ok(())
    }
    fn render_content(&mut self, frame: &mut Frame, view: View, screen: Rect) {
        let input = (view.focused && self.filter.is_some()).then(|| {
            InputArea::new(
                self.settings.input,
                view.outer,
                view.area,
                view.bordered,
                screen,
            )
        });
        self.help.render(
            frame,
            input.as_ref().map_or(view.area, |a| a.body),
            view.theme,
        );
        if let (Some(area), Some(filter)) = (input, self.filter.as_ref()) {
            area.render(frame, &filter.input, "/ ", view.focused, view.theme);
        }
    }
}
impl Widget for HelpPane {
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(crate::focus::Context {
            pane,
            kind: crate::focus::Kind::List,
            mode: self.mode(),
        })
    }
    type Settings = HelpSettings;
    type Message = Action;
    fn configure(&mut self, settings: &HelpSettings) {
        self.settings = *settings;
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.render_content(frame, view, frame.area());
    }
    fn event(&mut self, event: Event, _now: Instant) -> Outcome<Action> {
        match event {
            Event::Action(Action::Filter, _)
                if self.settings.filter_enabled && self.filter.is_none() =>
            {
                self.filter = Some(FilterSession::new(self.query(), self.offset()));
            }
            Event::Action(Action::Escape, _) if self.filter.is_some() => {
                let (query, offset) = self.filter.take().unwrap().cancel();
                self.help.set_query(query);
                self.help.restore_offset(offset);
            }
            Event::Action(Action::Accept, _) if self.filter.is_some() => {
                self.filter = None;
            }
            Event::Action(Action::Escape | Action::Help | Action::Parent, _) => {
                return Outcome::Message(Action::Escape);
            }
            Event::Action(action, count) => {
                let Some(motion) = crate::widget::motion(action, count, self.help.page_height())
                else {
                    return Outcome::Ignored;
                };
                self.help.move_view(motion);
            }
            Event::Key(key) if self.filter.is_some() => {
                use crossterm::event::{KeyCode, KeyEventKind};
                if key.kind == KeyEventKind::Release {
                    return Outcome::Ignored;
                }
                match key.code {
                    KeyCode::Esc => {
                        return self.event(Event::Action(Action::Escape, 1), _now);
                    }
                    KeyCode::Enter => {
                        return self.event(Event::Action(Action::Accept, 1), _now);
                    }
                    _ => {
                        let filter = self.filter.as_mut().unwrap();
                        filter.input.edit(key);
                        self.help.set_query(filter.input.value().into());
                    }
                }
            }
            Event::Paste(text) if self.filter.is_some() => {
                let filter = self.filter.as_mut().unwrap();
                filter.input.insert(&text);
                self.help.set_query(filter.input.value().into());
            }
            Event::Mouse(mouse) => {
                let Some(delta) = crate::scroll::wheel_delta(mouse) else {
                    return Outcome::Ignored;
                };
                self.scroll(delta);
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        crate::keys::Keymap::standard()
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
                ) || (b.action == Action::Filter && self.settings.filter_enabled)
            })
            .map(|b| b.kind(Kind::List).pane(pane).modes(&[Mode::Normal]))
            .chain([
                Binding::new(
                    vec![crate::keys::Key::code(crossterm::event::KeyCode::Esc)],
                    Action::Escape,
                    "Cancel filter / close help",
                )
                .modes(&[Mode::Normal, Mode::Filter])
                .pane(pane)
                .command_scope(crate::keys::CommandScope::Pane),
                Binding::new(
                    vec![crate::keys::Key::code(crossterm::event::KeyCode::Enter)],
                    Action::Accept,
                    "Keep filter",
                )
                .modes(&[Mode::Filter])
                .pane(pane)
                .command_scope(crate::keys::CommandScope::Pane),
            ])
            .collect()
    }
}
