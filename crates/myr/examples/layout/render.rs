use super::*;
use myr::focus::Target;

pub fn pane(
    page: &mut Page,
    frame: &mut Frame,
    target: Target,
    screen_area: Rect,
    focused: bool,
    theme: Theme,
    inputs: &mut InputRegions,
) {
    let screen = &page.layout;
    let settings = screen.pane(target.id).unwrap();

    let mut pane = Pane::new(&settings.title.value).focused(focused);
    if !settings.border.value {
        pane = pane.borderless();
    }
    if target.id == NOTES && page.note.value() != INITIAL_NOTE {
        pane = pane.title_right(theme.line("Draft", Role::Muted));
    }
    if target.id == TABLE {
        let mut spans = vec![];
        if settings
            .widget
            .get::<TableSettings>()
            .unwrap()
            .filter_enabled
            .value
            || !page.picker.query.value().is_empty()
        {
            if settings
                .widget
                .get::<TableSettings>()
                .unwrap()
                .filter_enabled
                .value
            {
                spans.push(theme.span("/", Role::Keybind));
            }
            spans.extend([
                theme.span(" Filter: ", Role::Muted),
                theme.span(
                    if page.picker.query.value().is_empty() {
                        "—"
                    } else {
                        page.picker.query.value()
                    },
                    Role::Text,
                ),
            ]);
        }
        if let Some(label) = page.table.sort_label(None) {
            spans.push(theme.span(format!("  Sort: {label}"), Role::Muted));
        }
        pane = pane.controls(spans.into());
    }
    let inner = pane.render(frame, target.area, theme);
    match target.id {
        TABLE => {
            let inner = if settings.border.value {
                inputs.bordered_pane_content(&[TABLE], target.area, inner)
            } else {
                inputs.pane_content(&[TABLE], inner)
            };
            let row = page
                .table
                .render(frame, inner, &mut page.picker.rows, focused, theme);
            if settings.border.value {
                pane::row_marker(frame, target.area, row, theme);
            }
        }
        HEADER => frame.render_widget(
            Paragraph::new(theme.line(
                format!("Fixed header · {} samples", page.picker.rows.ids().len()),
                Role::Strong,
            )),
            inner,
        ),
        NOTES => {
            let view = page.note.viewport(inner.width, inner.height);
            frame.render_widget(
                Paragraph::new(view.lines.join("\n")).style(theme.style(Role::Text)),
                inner,
            );
            view.scroll.render(frame, inner, theme);
            if focused && page.active_focus().context().mode == Mode::Insert && view.cursor_visible
            {
                frame.set_cursor_position((inner.x + view.cursor.0, inner.y + view.cursor.1));
            }
        }
        SUMMARY => frame.render_widget(
            Paragraph::new(format!(
                "{} visible samples\n\n{} columns × {} rows",
                page.picker.rows.ids().len(),
                screen_area.width,
                screen_area.height
            ))
            .wrap(Wrap { trim: false }),
            inner,
        ),
        _ => {}
    }
}
