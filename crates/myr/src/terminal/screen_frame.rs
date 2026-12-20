use crate::{
    focus::PaneId,
    layout::{ArrangeError, PaneControls, PaneWidgets, TooSmall},
    pane::PaneFrame,
    render::{Frame, Paragraph, Rect, Wrap},
};

/// Prepared by [`super::ConfiguredApplication::prepare_screen`] for one draw.
/// The body keeps at least one row when possible. On very short screens the
/// header shrinks first, then the footer. The frame borrows no app state.
#[must_use]
pub struct ScreenFrame {
    /// Rows above the panes, possibly empty.
    pub header: Rect,
    /// Area available for panes and resize guidance.
    pub body: Rect,
    /// The bottom row, empty if the screen has fewer than two rows.
    pub footer: Rect,
    /// Fixed panes and any float arranged within the body.
    pub panes: PaneFrame,
}

impl ScreenFrame {
    pub(super) fn prepare(
        frame: &mut Frame,
        mut controls: PaneControls<'_, impl PaneWidgets>,
        header_rows: u16,
        anchor: Option<PaneId>,
    ) -> Self {
        let [header, body, footer] = regions(frame.area(), header_rows);
        let panes = controls.prepare_anchored(body, anchor);
        if let Some(ArrangeError::Pane(problem)) = panes.error()
            && !body.is_empty()
        {
            let grid = controls.screen.layout().select(controls.terminal);
            let message = resize_message(problem, grid.single_full_span(), body, header_rows);
            frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: true }), body);
        }
        Self {
            header,
            body,
            footer,
            panes,
        }
    }
}

fn regions(area: Rect, header_rows: u16) -> [Rect; 3] {
    let header = Rect {
        height: header_rows.min(area.height.saturating_sub(2)),
        ..area
    };
    let footer_rows = u16::from(area.height >= 2);
    let body = Rect {
        y: header.bottom(),
        height: area.height - header.height - footer_rows,
        ..area
    };
    let footer = Rect {
        y: body.bottom(),
        height: footer_rows,
        ..area
    };
    [header, body, footer]
}

fn resize_message(problem: &TooSmall, full_span: bool, body: Rect, header_rows: u16) -> String {
    let minimum = problem.minimum;
    if full_span {
        let rows = u32::from(minimum.height) + u32::from(header_rows) + 1;
        let need = format!("Need {}×{rows}", minimum.width);
        let message = format!("Resize · {need}");
        if message.chars().count() <= usize::from(body.width) {
            message
        } else {
            need
        }
    } else {
        let available = problem.available;
        format!(
            "Resize · {} needs {}×{} cells (has {}×{})",
            problem.pane.0, minimum.width, minimum.height, available.width, available.height
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_partition_even_a_collapsed_or_offset_frame() {
        for height in 0..=8 {
            for requested in [0, 1, 2, u16::MAX] {
                let area = Rect::new(3, 7, 12, height);
                let [header, body, footer] = regions(area, requested);
                assert_eq!(header.y, area.y);
                assert_eq!(header.bottom(), body.y);
                assert_eq!(body.bottom(), footer.y);
                assert_eq!(footer.bottom(), area.bottom());
                assert_eq!(body.is_empty(), height == 0);
                assert_eq!(footer.height, u16::from(height >= 2));
                for region in [header, body, footer] {
                    assert_eq!((region.x, region.width), (area.x, area.width));
                }
            }
        }
    }
}
