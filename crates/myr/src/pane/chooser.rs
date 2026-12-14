use crate::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult},
    focus::{Context, Kind, PaneId},
    keys::Binding,
    layout::{FloatingPatch, PanePatch, PaneSettings, PaneSpec, ResolvedScreen, WidgetSettings},
    pane::Presentation,
    widget::{Event, Outcome, View},
};
use ratatui::{Frame, layout::Size};
use std::time::Instant;

pub const PANE_CHOOSER: PaneId = PaneId("panes");

/// Retained chooser content; `ConfigSession` supplies the current screen and handles focus.
pub struct PaneChooser {
    dialog: ChoiceDialog<PaneId>,
    entries: Vec<super::access::PaneEntry>,
    error: Option<String>,
}
impl Default for PaneChooser {
    fn default() -> Self {
        Self {
            dialog: super::access::choices(&[]),
            entries: vec![],
            error: None,
        }
    }
}
impl PaneChooser {
    pub fn spec() -> PaneSpec {
        PaneSpec {
            name: "panes".to_owned().into(),
            id: PANE_CHOOSER,
            kind: Kind::List,
            minimum: Size::new(20, 6),
            widget: WidgetSettings::default(),
            defaults: PanePatch {
                title: Some("Panes".to_owned().into()),
                floating: FloatingPatch {
                    width: Some(70.into()),
                    height: Some(20.into()),
                    ..Default::default()
                },
                ..Default::default()
            },
        }
    }
    pub fn update(&mut self, screen: &ResolvedScreen, terminal: Size) {
        let entries = super::access::pane_entries(screen, terminal);
        if entries != self.entries {
            let dialog = super::access::choices(&entries);
            self.dialog.update(dialog.picker, dialog.table);
            self.entries = entries;
        }
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }
    pub fn draw(&mut self, frame: &mut Frame, settings: &PaneSettings, presentation: Presentation) {
        let mut pane = presentation.pane(settings);
        if let Some(error) = &self.error {
            pane = pane.footer(super::Footer::new(
                presentation
                    .theme
                    .line(error.clone(), crate::theme::Role::Negative),
            ));
        }
        pane.with_widget(self)
            .draw(frame, presentation.area, presentation.theme);
    }
}
impl Widget for PaneChooser {
    type Settings = ();
    type Message = ChoiceResult<PaneId>;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        Widget::context(&self.dialog, pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.dialog.bindings(pane)
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        Widget::render(&mut self.dialog, frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        self.dialog.event(event, now)
    }
}
