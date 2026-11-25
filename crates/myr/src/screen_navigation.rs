use crate::{
    keys::{Action, Binding, BindingGroup, Key},
    theme::{Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    text::{Line, Span},
    widgets::Paragraph,
};

pub struct ScreenLink<Id> {
    pub route: Id,
    pub title: &'static str,
    pub hotkey: char,
    pub action: Action,
}

pub struct ScreenNavigation<Id> {
    links: Vec<ScreenLink<Id>>,
    hit_areas: Vec<(Rect, Id)>,
}
impl<Id: Clone + Eq> ScreenNavigation<Id> {
    pub fn new(links: Vec<ScreenLink<Id>>) -> Result<Self, &'static str> {
        for (index, link) in links.iter().enumerate() {
            if !link.hotkey.is_ascii_alphanumeric() {
                return Err("Screen hotkeys must be ASCII letters or digits");
            }
            if links[..index]
                .iter()
                .any(|other| link.route == other.route || link.hotkey == other.hotkey)
            {
                return Err("Screen identities and hotkeys must be unique");
            }
        }
        Ok(Self {
            links,
            hit_areas: vec![],
        })
    }
    pub fn bindings(&self) -> Vec<Binding> {
        self.links
            .iter()
            .map(|link| {
                Binding::new(vec![Key::char(link.hotkey)], link.action, link.title)
                    .group(BindingGroup::ScreenNavigation)
            })
            .collect()
    }
    pub fn target_at(&self, position: Position) -> Option<Id> {
        self.hit_areas
            .iter()
            .find(|(area, _)| area.contains(position))
            .map(|(_, id)| id.clone())
    }
    /// Compare concrete routes, including parameters; ancestry does not select a navigation link.
    pub fn render(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        current: &Id,
        enabled: bool,
        theme: Theme,
    ) {
        self.hit_areas.clear();
        if area.is_empty() {
            return;
        }
        let mut x = area.x;
        for link in &self.links {
            if x >= area.right() {
                break;
            }
            let style = theme.style(if enabled && &link.route == current {
                Role::Accent
            } else {
                Role::Muted
            });
            let line = Line::from(vec![
                Span::styled(
                    format!("{} ", link.hotkey),
                    if enabled {
                        theme.style(Role::Keybind)
                    } else {
                        theme.style(Role::Muted).bold()
                    },
                ),
                Span::styled(link.title, style),
            ]);
            let width = line.width().min(usize::from(area.right() - x)) as u16;
            let bounds = Rect::new(x, area.y, width, 1);
            if enabled {
                self.hit_areas.push((bounds, link.route.clone()));
            }
            frame.render_widget(Paragraph::new(line), bounds);
            x = x.saturating_add(width).saturating_add(3);
        }
    }
}
