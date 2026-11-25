use crate::{
    Widget,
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
    fn configure(&mut self, settings: &TextSettings) {
        self.settings = *settings;
    }
}
