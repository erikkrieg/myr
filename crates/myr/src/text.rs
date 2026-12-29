pub mod search;
mod semantic;
pub use semantic::{SemanticLine, TextLine};

use crate::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    scroll::{ScrollState, wheel_delta},
    widget::{Event, Outcome, View},
};
use ratatui::{Frame, text::Line};
use std::{convert::Infallible, time::Instant};

/// Controls how `TextView` fits source lines to the viewport.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "layout-config", derive(serde::Deserialize))]
#[cfg_attr(feature = "layout-config", serde(default, deny_unknown_fields))]
pub struct TextSettings {
    /// Wraps long lines by default. Set to `false` to clip them at the right edge.
    pub wrap: bool,
}
impl Default for TextSettings {
    fn default() -> Self {
        Self { wrap: true }
    }
}
impl TextSettings {
    /// Expose `wrap` as a boolean pane setting, using this value as its default.
    pub fn layout_settings(self) -> crate::layout::WidgetSettings {
        use crate::layout::{Options, WidgetSettings};
        let settings =
            WidgetSettings::new(Options::object([("wrap", self.wrap.into())]), |values| {
                values.only(&["wrap"])?;
                Ok(Self {
                    wrap: values.get("wrap")?.boolean()?.value,
                })
            });
        #[cfg(feature = "layout-config")]
        let settings = {
            use crate::layout::catalog::{Kind, Setting};
            settings.with_catalog_settings([Setting::new("wrap", Kind::Boolean, "Wrap long lines")])
        };
        settings
    }
}

/// Scrollable, searchable text with pane-scoped bindings for keyboard and help.
///
/// Rebuild the view as needed. The borrowed [`ScrollState`] keeps the query,
/// current match and viewport across draws. It also remembers line heights
/// for wrapping, so only visible lines need their colors resolved. Use fresh
/// state for a new document.
pub struct TextView<'a, L = Line<'static>> {
    /// Source lines in display order. Copying includes lines outside the viewport.
    pub lines: &'a [L],
    /// Scroll position shared with the application and updated by rendering and navigation.
    pub scroll: &'a mut ScrollState,
    /// Wrapping policy used on the next draw.
    pub settings: TextSettings,
}
impl<'a> TextView<'a> {
    /// Borrows Ratatui lines and the application's scroll state with wrapping enabled.
    pub fn new(lines: &'a [Line<'static>], scroll: &'a mut ScrollState) -> Self {
        Self {
            lines,
            scroll,
            settings: TextSettings::default(),
        }
    }
}
impl<'a> TextView<'a, SemanticLine> {
    /// Borrow semantic content; palette changes affect rendering without replacing text or scroll state.
    pub fn semantic(lines: &'a [SemanticLine], scroll: &'a mut ScrollState) -> Self {
        Self {
            lines,
            scroll,
            settings: TextSettings::default(),
        }
    }
}
impl<L: TextLine> Widget for TextView<'_, L> {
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
        let mut search = self
            .scroll
            .search
            .take()
            .filter(|_| self.lines.iter().any(TextLine::searchable));
        let area = search
            .as_mut()
            .map_or(view.area, |state| state.prepare(frame, view, self.lines));
        let wrap = self.settings.wrap;
        if let Some(layout) = self.scroll.layout_text(area, wrap, self.lines.len(), |i| {
            self.lines[i].layout_line(view.theme)
        }) {
            if let Some(state) = &mut search {
                state.center_match(self.scroll, layout.content, layout.reflow);
            }
            let range = self.scroll.visible_lines(self.lines.len());
            let mut lines = self.lines[range.clone()]
                .iter()
                .map(|line| line.resolve(view.theme))
                .collect::<Vec<_>>();
            if let Some(state) = &search {
                state.highlight_visible(
                    &mut lines,
                    range.start,
                    wrap,
                    layout.content.width,
                    view.theme,
                );
            }
            self.scroll
                .draw_text(frame, layout, lines.into(), view.theme);
        }
        self.scroll.search = search;
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Infallible> {
        if search::handle(&event, self.lines, self.scroll) {
            return Outcome::Handled;
        }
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
            mode: if self
                .scroll
                .search
                .as_deref()
                .is_some_and(search::Search::editing)
                && self.lines.iter().any(TextLine::searchable)
            {
                Mode::Filter
            } else {
                Mode::Normal
            },
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut keys = bindings(pane);
        if self.lines.iter().any(TextLine::searchable) {
            keys.extend(search::bindings(pane, self.scroll.search.is_some()));
        }
        keys
    }
    fn configure(&mut self, settings: &TextSettings) {
        self.settings = *settings;
    }
}

/// Scrolling only. Delegate [`Widget::bindings`] and [`Widget::context`] to
/// the [`TextView`] itself to include its search controls and input mode.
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
    fn semantic_text_recolors_without_replacing_content_or_scroll() {
        use crate::theme::{BuiltinTheme, Role, Theme};
        use ratatui::{
            Terminal,
            backend::TestBackend,
            style::{Modifier, Style},
        };
        let lines = vec![
            SemanticLine::new("first", Role::Text),
            SemanticLine::new("second", Role::Positive),
            SemanticLine::new("third", Role::Negative),
            SemanticLine::new("fourth", Role::Strong)
                .style(Style::default().remove_modifier(Modifier::BOLD)),
        ];
        let mut scroll = ScrollState::default();
        scroll.update(4, 2);
        scroll.scroll(1);
        let mut widget = TextView::semantic(&lines, &mut scroll);
        let mut terminal = Terminal::new(TestBackend::new(20, 2)).unwrap();
        for color in [true, false] {
            for palette in [BuiltinTheme::Paper, BuiltinTheme::Slate] {
                let theme = Theme::builtin(palette, color);
                terminal
                    .draw(|f| {
                        widget.render(
                            f,
                            View {
                                area: f.area(),
                                outer: f.area(),
                                bordered: false,
                                focused: true,
                                theme,
                            },
                        )
                    })
                    .unwrap();
                assert_eq!(widget.scroll.offset(), 1);
                assert_eq!(terminal.backend().buffer()[(0, 0)].symbol(), "s");
                assert_eq!(
                    terminal.backend().buffer()[(0, 0)].fg,
                    theme.style(Role::Positive).fg.unwrap_or_default()
                );
                assert!(
                    !lines[3].resolve(theme).spans[0]
                        .style
                        .add_modifier
                        .contains(Modifier::BOLD)
                );
                assert_eq!(widget.copy_text().unwrap(), "first\nsecond\nthird\nfourth");
            }
        }
    }

    #[cfg(feature = "json5")]
    #[test]
    fn semantic_json5_preserves_source_across_palettes() {
        use crate::theme::{BuiltinTheme, Theme};
        let json = "{\n\n  value: 12, // note\n}\n";
        let source = crate::json5::semantic(json);
        assert_eq!(
            source
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
            json
        );
        for builtin in [BuiltinTheme::Paper, BuiltinTheme::Slate] {
            let theme = Theme::builtin(builtin, true);
            assert_eq!(
                source
                    .iter()
                    .map(|line| line.resolve(theme))
                    .collect::<Vec<_>>(),
                crate::json5::highlight(json, theme)
            );
        }
    }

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
