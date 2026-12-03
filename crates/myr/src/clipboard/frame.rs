use crate::{
    Widget,
    focus::{Context, Mode},
    interaction::InputDispatcher,
};
use ratatui::layout::Rect;
use std::cell::RefCell;

// Borrowed widgets cannot outlive a draw. Inspect only the requested pane while
// it renders; ordinary frames never materialize rich clipboard content.
thread_local! {
    static REQUEST: RefCell<Option<CopyRequest>> = const { RefCell::new(None) };
}
pub(crate) struct CopyRequest {
    pub context: Context,
    pub area: Rect,
    pub text: Option<String>,
    pub regions: Option<Vec<Rect>>,
    pub allowed: bool,
}
impl CopyRequest {
    pub(crate) fn new(context: Context, area: Rect) -> Self {
        Self {
            context,
            area,
            text: None,
            regions: None,
            allowed: matches!(context.mode, Mode::Normal | Mode::Visual),
        }
    }
}
pub(crate) struct FrameCopy {
    previous: Option<CopyRequest>,
}
impl FrameCopy {
    pub(crate) fn begin(request: Option<CopyRequest>) -> Self {
        Self {
            previous: REQUEST.with(|slot| slot.replace(request)),
        }
    }
    pub(crate) fn finish(self) -> Option<CopyRequest> {
        REQUEST.with(|slot| slot.borrow_mut().take())
    }
}
impl Drop for FrameCopy {
    fn drop(&mut self) {
        REQUEST.with(|slot| slot.replace(self.previous.take()));
    }
}
pub(crate) fn capture(area: Rect, widget: &impl Widget) {
    REQUEST.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(request) = slot.as_mut().filter(|r| r.area == area) else {
            return;
        };
        let context = InputDispatcher::context_for(request.context, widget);
        request.allowed = matches!(context.mode, Mode::Normal | Mode::Visual);
        if request.allowed {
            request.text = widget.copy_text();
            request.regions = widget.copy_regions();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus::{Kind, PaneId};
    use std::cell::Cell;

    struct CountCopies(Cell<usize>);
    impl Widget for CountCopies {
        type Settings = ();
        type Message = std::convert::Infallible;
        fn render(&mut self, _: &mut ratatui::Frame, _: crate::widget::View) {}
        fn configure(&mut self, _: &()) {}
        fn copy_text(&self) -> Option<String> {
            self.0.set(self.0.get() + 1);
            Some("whole content".into())
        }
    }
    #[test]
    fn clipboard_frame_requests_are_lazy_and_survive_nested_or_aborted_draws() {
        let widget = CountCopies(Cell::new(0));
        let area = Rect::new(0, 0, 10, 5);
        let ordinary = FrameCopy::begin(None);
        capture(area, &widget);
        assert!(ordinary.finish().is_none());
        assert_eq!(widget.0.get(), 0);
        let context = Context {
            pane: PaneId("body"),
            kind: Kind::Display,
            mode: Mode::Normal,
        };
        let outer = FrameCopy::begin(Some(CopyRequest::new(context, area)));
        let _ = std::panic::catch_unwind(|| {
            let _inner = FrameCopy::begin(None);
            panic!("aborted inner render");
        });
        capture(Rect::new(11, 0, 10, 5), &widget);
        assert_eq!(widget.0.get(), 0);
        capture(area, &widget);
        assert_eq!(
            outer.finish().unwrap().text.as_deref(),
            Some("whole content")
        );
        assert_eq!(widget.0.get(), 1);
        capture(area, &widget);
        assert_eq!(
            widget.0.get(),
            1,
            "Finished requests do not leak into later frames"
        );
    }
}
