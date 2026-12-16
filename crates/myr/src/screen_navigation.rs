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

/// One destination in the navigation bar, with a label and a keyboard shortcut.
pub struct ScreenLink<Id> {
    /// Route used for exact highlighting and returned by `ScreenNavigation::target_at`.
    pub route: Id,
    /// Label displayed beside the hotkey and used to describe its binding.
    pub title: &'static str,
    /// ASCII letter or digit that triggers the action in Normal mode.
    pub hotkey: char,
    /// Action the application handles to open `route` from the keyboard.
    pub action: Action,
}

/// A single row of screen links with keyboard bindings and clickable labels.
pub struct ScreenNavigation<Id> {
    links: Vec<ScreenLink<Id>>,
    hit_areas: Vec<(Rect, Id)>,
}
impl<Id: Clone + Eq> ScreenNavigation<Id> {
    /// Takes links in display order. Rejects duplicate routes, duplicate hotkeys, and
    /// any hotkey that is not an ASCII letter or digit. Hotkeys are case-sensitive.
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
    /// Returns one Normal mode binding per link, in display order. Numeric hotkeys
    /// conflict with counted motions when building a keymap.
    pub fn bindings(&self) -> Vec<Binding> {
        self.links
            .iter()
            .map(|link| {
                Binding::new(vec![Key::char(link.hotkey)], link.action, link.title)
                    .group(BindingGroup::ScreenNavigation)
            })
            .collect()
    }
    /// Clones the route under the terminal cell `position` in the last render.
    /// Returns `None` outside visible links, before rendering, or when links were disabled.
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
