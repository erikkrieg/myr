use super::*;
use myr::{crossterm::event::MouseEvent, scroll::wheel_delta};

impl Playground {
    pub(super) fn scroll_at(&mut self, event: MouseEvent) -> bool {
        let Some(amount) = wheel_delta(event) else {
            return false;
        };
        let position = Position::new(event.column, event.row);
        if self
            .filter
            .as_ref()
            .is_some_and(|filter| filter.area.contains(position))
        {
            return false;
        }
        let target = self.router.current().state.focus.target_at(position);
        if let Some(edit) = self.editing_mut() {
            return match &mut edit.widget {
                editing::EditWidget::Form(form) => form.scroll_at(position, amount),
                editing::EditWidget::External(editor) if target == Some(EDITOR) => {
                    editor.scroll(amount)
                }
                _ => false,
            };
        }
        match self.overlays.last_mut() {
            Some(Overlay::Sort { picker, .. }) if target == Some(SORT_OPTIONS) => {
                picker.rows.scroll(amount)
            }
            Some(Overlay::History { picker, .. }) if target == Some(HISTORY) => {
                picker.rows.scroll(amount)
            }
            Some(Overlay::Help(help)) if target == Some(HELP) => help.scroll(amount),
            Some(Overlay::Record { scroll, .. }) if target == Some(FLOATING_RECORD) => {
                scroll.scroll(amount)
            }
            Some(Overlay::Picker {
                picker,
                preview_scroll,
                ..
            }) => match target {
                Some(RESULTS) => picker.rows.scroll(amount),
                Some(PICKER_PREVIEW) => preview_scroll.scroll(amount),
                _ => false,
            },
            Some(_) => false,
            None => match &mut self.router.current_mut().state.screen {
                Screen::Examples => match target {
                    Some(TABLE) => {
                        let before = self.state.rows.current().copied();
                        let changed = self.state.rows.scroll(amount);
                        if before != self.state.rows.current().copied() {
                            self.state.preview_scroll.restore_offset(0);
                        }
                        changed
                    }
                    Some(PREVIEW) => self.state.preview_scroll.scroll(amount),
                    _ => false,
                },
                Screen::Record {
                    scroll, related, ..
                } => match target {
                    Some(DETAILS) => scroll.scroll(amount),
                    Some(RELATED) => related.scroll(amount),
                    _ => false,
                },
                Screen::Edit(_) => false,
            },
        }
    }
}
