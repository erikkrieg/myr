use crate::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    scroll::{ScrollState, wheel_delta},
    widget::{Event, Outcome, View},
};
use ratatui::{Frame, text::Line};
use std::{convert::Infallible, time::Instant};

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "layout-config", derive(serde::Deserialize))]
#[cfg_attr(feature = "layout-config", serde(default, deny_unknown_fields))]
pub struct TextSettings {
    pub wrap: bool,
}
impl Default for TextSettings {
    fn default() -> Self {
        Self { wrap: true }
    }
}

/// Scrollable text with pane-scoped navigation bindings for keyboard and help.
/// Content and scroll state remain borrowed from the application.
pub struct TextView<'a> {
    pub lines: &'a [Line<'static>],
    pub scroll: &'a mut ScrollState,
    pub settings: TextSettings,
}
impl<'a> TextView<'a> {
    pub fn new(lines: &'a [Line<'static>], scroll: &'a mut ScrollState) -> Self {
        Self {
            lines,
            scroll,
            settings: TextSettings::default(),
        }
    }
}
impl Widget for TextView<'_> {
    type Settings = TextSettings;
    type Message = Infallible;
    fn copy_regions(&self) -> Option<Vec<ratatui::layout::Rect>> {
        Some(self.scroll.text_area().into_iter().collect())
    }
    fn copy_text(&self) -> Option<String> {
        Some(
            self.lines
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.scroll.render_text_with_wrap(
            frame,
            view.area,
            self.lines.to_vec(),
            view.theme,
            self.settings.wrap,
        );
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Infallible> {
        match event {
            Event::Action(action, count) => {
                let Some(motion) = crate::widget::motion(action, count, self.scroll.visible())
                else {
                    return Outcome::Ignored;
                };
                self.scroll.move_view(motion);
            }
            Event::Mouse(mouse) => {
                let Some(delta) = wheel_delta(mouse) else {
                    return Outcome::Ignored;
                };
                self.scroll.scroll(delta);
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            kind: Kind::Display,
            mode: Mode::Normal,
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        bindings(pane)
    }
    fn configure(&mut self, settings: &TextSettings) {
        self.settings = *settings;
    }
}

/// Scrolling bindings for custom text widgets that compose `TextView`.
pub fn bindings(pane: PaneId) -> Vec<Binding> {
    use crossterm::event::KeyCode;
    [
        (vec![Key::char('j')], Action::Down, "Scroll down"),
        (vec![Key::code(KeyCode::Down)], Action::Down, "Scroll down"),
        (vec![Key::char('k')], Action::Up, "Scroll up"),
        (vec![Key::code(KeyCode::Up)], Action::Up, "Scroll up"),
        (
            vec![Key::char('g'), Key::char('g')],
            Action::First,
            "Scroll to top",
        ),
        (vec![Key::char('G')], Action::Last, "Scroll to bottom"),
        (vec![Key::ctrl('d')], Action::HalfDown, "Half-page down"),
        (vec![Key::ctrl('u')], Action::HalfUp, "Half-page up"),
    ]
    .into_iter()
    .map(|(keys, action, label)| {
        Binding::new(keys, action, label)
            .pane(pane)
            .kind(Kind::Display)
            .command_scope(CommandScope::Pane)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        actions::ActionCatalog,
        focus::{Focus, Target},
        interaction::{InputDispatcher, InputResult},
        keys::{DefaultBindings, Keymap, KeymapOptions},
        pane::PaneHost,
    };
    use crossterm::event::{KeyCode, KeyModifiers, MouseEvent, MouseEventKind};
    use ratatui::layout::Rect;

    #[test]
    fn scrolling_bindings_drive_input_and_discovery_without_row_actions() {
        let id = PaneId("text");
        let mut scroll = ScrollState::default();
        scroll.update(40, 10);
        let mut text = TextView::new(&[], &mut scroll);
        let mut focus = Focus::new(vec![Target::new(id, Kind::Display)], id).unwrap();
        focus.set_area(id, Rect::new(0, 0, 40, 10));
        let mut host = PaneHost::<()>::default();
        let mut input = InputDispatcher::new(
            Keymap::with_options(
                Keymap::defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation]),
                KeymapOptions {
                    counted_motions: true,
                },
            )
            .unwrap(),
        );
        let active = input.active_for(focus.context(), &text).unwrap();
        let actions = active.actions(&ActionCatalog::default());
        assert!(
            actions
                .entries
                .iter()
                .any(|a| a.action == Action::Down && a.label == "Scroll down")
        );
        assert!(!actions.entries.iter().any(|a| matches!(
            a.action,
            Action::Filter | Action::Sort | Action::Toggle | Action::Accept
        )));
        let mut key = |code: KeyCode| {
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut text,
                    Event::Key(code.into()),
                    Instant::now(),
                )
                .unwrap()
        };
        for code in [KeyCode::Char('3'), KeyCode::Char('j'), KeyCode::Up] {
            key(code);
        }
        assert_eq!(text.scroll.offset(), 2);
        for (key, offset) in [
            (Key::ctrl('d'), 7),
            (Key::ctrl('u'), 2),
            (Key::char('G'), 30),
        ] {
            assert_eq!(
                input
                    .event(
                        &mut host,
                        &mut focus,
                        &mut text,
                        Event::Key(crossterm::event::KeyEvent::new(key.code, key.modifiers)),
                        Instant::now()
                    )
                    .unwrap(),
                InputResult::Handled
            );
            assert_eq!(text.scroll.offset(), offset);
        }
        for _ in 0..2 {
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut text,
                    Event::Key(KeyCode::Char('g').into()),
                    Instant::now(),
                )
                .unwrap();
        }
        assert_eq!(text.scroll.offset(), 0);
        input
            .event(
                &mut host,
                &mut focus,
                &mut text,
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::ScrollDown,
                    column: 2,
                    row: 2,
                    modifiers: KeyModifiers::NONE,
                }),
                Instant::now(),
            )
            .unwrap();
        assert!(text.scroll.offset() > 0);
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut text,
                    Event::Key(KeyCode::Char('/').into()),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Ignored
        );
        focus.set_mode(Mode::Pane);
        let active = input.active_for(focus.context(), &text).unwrap();
        assert_eq!(active.context.mode, Mode::Pane);
        assert!(!active.bindings().any(|b| b.action == Action::Down));
        assert!(active.bindings().any(|b| b.action == Action::FocusDown));
    }
}
