use super::*;
use myr::ratatui::{
    layout::{Constraint, Layout},
    widgets::Paragraph,
};
use myr::{
    input_area::{InputLine, InputPresentation},
    loading::LoadStatus,
    pane::{self, Footer, Pane, Placement},
};

pub fn draw(app: &mut App, frame: &mut Frame) {
    let theme = app.theme;
    let now = Instant::now();
    let parts = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(frame.area());
    let route = app.router.current().route();
    let title = match route {
        Route::List => "Background example / Records".into(),
        Route::Record(id, _) => format!("Background example / Records / Record {id}"),
        Route::Edit(id, _) => format!("Background example / Records / Record {id} / Edit"),
    };
    frame.render_widget(Paragraph::new(theme.line(title, Role::Strong)), parts[0]);
    let status = if app.writes.pending().is_some() {
        "Saving… Write continues if you navigate."
    } else if app.message.is_empty()
        && let Page::Edit { feedback, .. } = &app.router.current().state
    {
        feedback
    } else {
        &app.message
    };
    let content = Pane::new(match route {
        Route::List => "Record list",
        Route::Record(_, mode) => mode.label(),
        Route::Edit(..) => "Edit record",
    })
    .focused(app.overlay.is_none())
    .footer(Footer::new(theme.line(status, Role::Muted)))
    .render(frame, parts[1], theme);
    app.focus.clear_areas();
    match &mut app.router.current_mut().state {
        Page::List => {
            app.focus.set_area(LIST, content);
            let areas =
                Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(content);
            frame.render_widget(
                Paragraph::new(myr::ratatui::text::Line::from(vec![
                    theme.span("/", Role::Keybind),
                    theme.span(" Filter: ", Role::Muted),
                    theme.span(
                        if app.list.query.value().is_empty() {
                            "—"
                        } else {
                            app.list.query.value()
                        },
                        Role::Text,
                    ),
                    theme.span(
                        format!(" · Sort: {}", app.table.sort_label(None).unwrap()),
                        Role::Muted,
                    ),
                ])),
                areas[0],
            );
            let row = app.table.render(
                frame,
                areas[1],
                &mut app.list.rows,
                app.overlay.is_none(),
                theme,
            );
            pane::row_marker(frame, parts[1], row, theme);
        }
        Page::Record { data, context, .. } => {
            let panes = if content.width >= 85 {
                Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)])
                    .split(content)
            } else {
                Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .split(content)
            };
            app.focus.set_area(LIST, panes[0]);
            app.focus.set_area(CONTEXT, panes[1]);
            let mut pane =
                Pane::new("Record").focused(app.overlay.is_none() && app.focus.is_focused(LIST));
            if let Some(status) = LoadStatus::for_resource(data) {
                pane = pane.title_right(status.line(now, theme));
            }
            let body = pane.render(frame, panes[0], theme);
            let mut lines = vec![];
            if let Some(record) = data.value() {
                lines.push(theme.line(&record.name, Role::Strong));
                lines.push(theme.line(format!("Saved revision {}", record.revision), Role::Muted));
            } else if data.error().is_none() {
                lines.push(theme.line("No record loaded", Role::Muted));
            }
            if let Some(error) = data.error() {
                if !lines.is_empty() {
                    lines.push("".into());
                }
                lines.push(theme.line(error, Role::Negative));
            }
            frame.render_widget(
                Paragraph::new(lines).wrap(myr::ratatui::widgets::Wrap { trim: false }),
                body,
            );
            let mut pane = Pane::new("Context")
                .focused(app.overlay.is_none() && app.focus.is_focused(CONTEXT));
            if let Some(status) = LoadStatus::for_resource(context) {
                pane = pane.title_right(status.line(now, theme));
            }
            let body = pane.render(frame, panes[1], theme);
            let mut lines = vec![];
            if let Some(value) = context.value() {
                lines.push(theme.line(value, Role::Text));
            } else if context.error().is_none() {
                lines.push(theme.line("No context loaded", Role::Muted));
            }
            if let Some(error) = context.error() {
                if !lines.is_empty() {
                    lines.push("".into());
                }
                lines.push(theme.line(error, Role::Negative));
            }
            frame.render_widget(
                Paragraph::new(lines).wrap(myr::ratatui::widgets::Wrap { trim: false }),
                body,
            );
        }
        Page::Edit {
            form,
            record,
            saving,
            ..
        } => {
            let areas =
                Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(content);
            frame.render_widget(
                Paragraph::new(theme.line(
                    format!(
                        "Base revision {} · {}",
                        record.revision,
                        if saving.is_some() {
                            "Saving"
                        } else if form.is_dirty() {
                            "Unsaved changes"
                        } else {
                            "Saved"
                        }
                    ),
                    Role::Muted,
                )),
                areas[0],
            );
            form.render(
                frame,
                areas[1],
                &mut app.focus,
                app.overlay.is_none() && saving.is_none(),
                theme,
            );
        }
    }
    if let Some(filter) = &app.filter {
        InputLine {
            title: "Filter",
            prefix: "/ ",
            presentation: InputPresentation::BottomBorder,
            active: true,
        }
        .render_on_border(frame, parts[1], &filter.input, theme);
    }
    let mode = match &app.overlay {
        Some(Overlay::Commands(_)) => Mode::Command,
        Some(Overlay::Logs(view)) => view.mode(),
        Some(Overlay::Choices { dialog, .. }) => dialog.context().mode,
        None => app.focus.context().mode,
    };
    frame.render_widget(
        Paragraph::new(theme.line(mode.label(), Role::Muted)),
        parts[2],
    );
    if let Some(overlay) = &mut app.overlay {
        let area = pane::clear_overlay(
            frame,
            parts[1],
            Placement::Center {
                width: 84,
                height: 18,
            },
        );
        match overlay {
            Overlay::Logs(view) => {
                let content = Pane::new("Logs")
                    .focused(true)
                    .controls(view.controls(theme))
                    .render(frame, area, theme);
                view.render(frame, content, theme);
                if let Some(input) = view.filter_input() {
                    InputLine {
                        title: "Filter",
                        prefix: "/ ",
                        presentation: InputPresentation::BottomBorder,
                        active: true,
                    }
                    .render_on_border(frame, area, input, theme);
                }
            }
            Overlay::Choices { dialog, .. } => dialog.render(frame, area, theme),
            Overlay::Commands(dialog) => dialog.render(frame, area, theme),
        }
    }
}
