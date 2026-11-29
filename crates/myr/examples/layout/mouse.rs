use super::*;
use myr::{
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    ratatui::layout::Position,
    scroll::wheel_delta,
};

impl App {
    pub fn mouse(&mut self, event: MouseEvent) -> bool {
        let position = Position::new(event.column, event.row);
        let click =
            event.kind == MouseEventKind::Down(MouseButton::Left) && event.modifiers.is_empty();
        let wheel = wheel_delta(event);
        if let Some(overlay) = &mut self.overlay {
            if !self.overlay_area.contains(position) {
                return false;
            }
            match overlay {
                Overlay::Themes(_) => return false,
                Overlay::Help(help) => {
                    return wheel.is_some_and(|amount| help.scroll(amount));
                }
                Overlay::Diagnostics(view) => {
                    return wheel.is_some_and(|amount| view.scroll(amount));
                }
                Overlay::Commands(dialog) => {
                    if click {
                        return dialog.focus_at(position).is_some();
                    }
                    if let Some(amount) = wheel {
                        return dialog.scroll(amount);
                    }
                }
                Overlay::Panes(dialog) => {
                    if click {
                        return dialog.focus_at(position).is_some();
                    }
                    if let Some(amount) = wheel {
                        return dialog.picker.rows.scroll(amount);
                    }
                }
                Overlay::Choices(dialog, _) => {
                    if click {
                        return dialog.focus_at(position).is_some();
                    }
                    if let Some(amount) = wheel {
                        return dialog.picker.rows.scroll(amount);
                    }
                }
            }
            return false;
        }
        if click && self.error_area.contains(position) {
            self.action(Action::Custom("configErrors"));
            return true;
        }
        if self.filter_area.contains(position) {
            return false;
        }
        let page = &mut self.router.current_mut().state;
        let Some(target) = page.active_focus().target_at(position) else {
            return false;
        };
        if click {
            self.keys.reset();
            if self.filter.take().is_some() {
                page.active_focus_mut().set_mode(Mode::Normal);
            }
            page.active_focus_mut().focus_visible(target);
            if target == TABLE
                && let Some(id) = page.picker.rows.row_at(position).copied()
            {
                page.picker.rows.select(&id);
            }
            return true;
        }
        if target == NOTES
            && let Some(amount) = wheel
        {
            return page.note.scroll(amount);
        }
        if target == TABLE
            && let Some(amount) = wheel
        {
            return page.picker.rows.scroll(amount);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend};
    fn click(app: &mut App, x: u16, y: u16) {
        app.event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        }));
    }
    #[test]
    fn clicks_focus_panes_and_rows_without_crossing_overlay_scopes() {
        let (panes, screens) = definitions();
        let mut app = App::new(
            ApplicationDefinition::new(panes, screens)
                .with_app_settings(options::app_settings())
                .resolve(&Overrides::default())
                .unwrap(),
        )
        .unwrap();
        let mut terminal = Terminal::new(TestBackend::new(120, 34)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        assert!(app.capture_mouse());
        click(&mut app, 65, 4);
        assert!(app.router.current().state.focus.is_focused(NOTES));
        click(&mut app, 5, 6);
        assert!(app.router.current().state.focus.is_focused(TABLE));
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&1));
        app.action(Action::Filter);
        terminal.draw(|f| app.draw(f)).unwrap();
        let input = app.filter_area;
        click(&mut app, input.x, input.y);
        assert!(app.filter.is_some());
        click(&mut app, 65, 4);
        assert!(app.filter.is_none());
        app.action(Action::Help);
        terminal.draw(|f| app.draw(f)).unwrap();
        click(&mut app, 3, 6);
        assert!(app.router.current().state.focus.is_focused(NOTES));
        app.overlay = None;
        terminal.draw(|f| app.draw(f)).unwrap();
        assert!(app.event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 5,
            row: 6,
            modifiers: KeyModifiers::NONE
        })));
        assert!(
            app.router
                .current()
                .state
                .picker
                .rows
                .scroll_metrics()
                .offset
                > 0
        );
        assert!(app.router.current().state.focus.is_focused(NOTES));
    }
}
