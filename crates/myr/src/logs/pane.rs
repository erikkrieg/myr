use super::{LogEntry, LogView};
use crate::{
    Widget,
    focus::{Kind, Mode, PaneId},
    input::TextInput,
    input_area::{InputArea, InputPlacement, InputScope},
    keys::{Action, Binding, CommandScope, Key},
    layout::{Error, Options, PanePatch, PaneSettings, PaneSpec, WidgetSettings},
    pane::Presentation,
    theme::Theme,
    widget::{Draw, Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind};
use ratatui::{
    Frame,
    layout::{Rect, Size},
    text::Line,
};
use std::time::Instant;

/// Filter controls and input placement for a `LogPane`.
#[derive(Clone, Copy, Debug)]
pub struct LogSettings {
    /// Enable the filter action and hint by default. Disabling them keeps active edits.
    pub filter_enabled: bool,
    /// Where to show the filter editor. Defaults to the pane's bottom border.
    pub input: InputPlacement,
}
impl Default for LogSettings {
    fn default() -> Self {
        Self {
            filter_enabled: true,
            input: InputPlacement::bottom_border(),
        }
    }
}
impl LogSettings {
    /// Provide defaults and validation for `filter.enable`, `filter.location` and `input`.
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

/// A configurable fixed or floating logs pane. Hosts supply snapshots and own logging/storage.
pub struct LogPane {
    view: LogView,
    settings: LogSettings,
}
impl LogPane {
    /// Take ownership of the initial entries in display order, with filtering enabled.
    pub fn new(entries: Vec<LogEntry>) -> Self {
        Self {
            view: LogView::new(entries),
            settings: LogSettings::default(),
        }
    }
    /// Create a preview pane specification with layout name `name`, focus ID `id`
    /// and a minimum size of 16 columns by 4 rows.
    pub fn spec(name: impl Into<String>, id: PaneId) -> PaneSpec {
        PaneSpec {
            name: name.into().into(),
            id,
            kind: Kind::Preview,
            minimum: Size::new(16, 4),
            widget: LogSettings::registration(),
            defaults: PanePatch {
                title: Some("Logs".to_owned().into()),
                ..PanePatch::default()
            },
        }
    }
    /// Show a source label above the entries. A path is displayed as text without opening it.
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.view = self.view.with_source(source);
        self
    }
    /// Show a collection or storage error above the entries, independent of the filter.
    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.view = self.view.with_error(error);
        self
    }
    /// Stable entry IDs preserve the viewport while updates retain the active filter.
    pub fn update(&mut self, entries: Vec<LogEntry>, error: Option<String>) -> bool {
        self.view.update(entries, error)
    }
    /// Borrow the text currently filtering operations and messages, including active edits.
    pub fn query(&self) -> &str {
        self.view.query()
    }
    /// Count wrapped rows above the viewport, including rows for the source and error.
    pub fn offset(&self) -> usize {
        self.view.offset()
    }
    /// Return the full filtered log as styled lines before wrapping or scrolling.
    pub fn lines(&self, theme: Theme) -> Vec<Line<'static>> {
        self.view.lines(theme)
    }
    /// Return `Mode::Filter` only during editing. An accepted filter uses `Mode::Normal`.
    pub fn mode(&self) -> Mode {
        self.view.mode()
    }
    /// Borrow the active editor, returning `None` outside filter mode.
    pub fn filter_input(&self) -> Option<&TextInput> {
        self.view.filter_input()
    }
    /// Return the configured scope and presentation of the filter editor.
    pub fn input_placement(&self) -> InputPlacement {
        self.settings.input
    }
    /// Scroll by wrapped rows. Positive values move down, negative values move up.
    /// Return `true` only if the offset changed.
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.view.scroll(amount)
    }
    /// Build the shortcut and query hint, or return `None` when filtering is disabled.
    pub fn controls(&self, theme: Theme) -> Option<Line<'static>> {
        self.settings
            .filter_enabled
            .then(|| self.view.controls(theme))
    }
    /// Apply the settings and draw the pane. Only an active pane shows the filter
    /// editor. Return an error before drawing if the widget settings type differs
    /// from `LogSettings`.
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
        let input = (view.focused && self.filter_input().is_some()).then(|| {
            InputArea::new(
                self.settings.input,
                view.outer,
                view.area,
                view.bordered,
                screen,
            )
        });
        self.view.render(
            frame,
            input.as_ref().map_or(view.area, |a| a.body),
            view.theme,
        );
        if let (Some(area), Some(filter)) = (input, self.filter_input()) {
            area.render(frame, filter, "/ ", view.focused, view.theme);
        }
    }
}
impl Widget for LogPane {
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(crate::focus::Context {
            pane,
            kind: crate::focus::Kind::Preview,
            mode: self.mode(),
        })
    }
    type Settings = LogSettings;
    type Message = Action;
    fn configure(&mut self, settings: &LogSettings) {
        self.settings = *settings;
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.render_content(frame, view, frame.area());
    }
    fn event(&mut self, event: Event, _now: Instant) -> Outcome<Action> {
        match event {
            Event::Action(Action::Filter, _) if self.settings.filter_enabled => {
                self.view.action(Action::Filter);
            }
            Event::Action(action @ (Action::Escape | Action::Accept), _)
                if self.filter_input().is_some() =>
            {
                self.view.action(action);
            }
            Event::Action(Action::Escape | Action::Parent, _) => {
                return Outcome::Message(Action::Escape);
            }
            Event::Action(action, count) => {
                let Some(motion) = crate::widget::motion(action, count, self.view.scroll.visible())
                else {
                    return Outcome::Ignored;
                };
                self.view.scroll.move_view(motion);
            }
            Event::Key(key) if self.filter_input().is_some() => {
                if key.kind == KeyEventKind::Release {
                    return Outcome::Ignored;
                }
                match key.code {
                    KeyCode::Esc => return self.event(Event::Action(Action::Escape, 1), _now),
                    KeyCode::Enter => return self.event(Event::Action(Action::Accept, 1), _now),
                    _ => self.view.text(key),
                }
            }
            Event::Paste(text) if self.filter_input().is_some() => self.view.paste(&text),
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
        super::bindings(pane)
            .into_iter()
            .filter(|b| b.action != Action::Filter || self.settings.filter_enabled)
            .map(|b| b.modes(&[Mode::Normal]))
            .chain([
                Binding::new(
                    vec![Key::code(KeyCode::Esc)],
                    Action::Escape,
                    "Cancel filter / close logs",
                )
                .modes(&[Mode::Normal, Mode::Filter])
                .pane(pane)
                .command_scope(CommandScope::Pane),
                Binding::new(
                    vec![Key::code(KeyCode::Enter)],
                    Action::Accept,
                    "Keep filter",
                )
                .modes(&[Mode::Filter])
                .pane(pane)
                .command_scope(CommandScope::Pane),
            ])
            .collect()
    }
}
