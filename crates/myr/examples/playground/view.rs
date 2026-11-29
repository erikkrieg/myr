use super::*;
use myr::{
    pane::{self, Pane, Placement},
    ratatui::{
        layout::{Constraint, Layout, Rect},
        widgets::{Bar, BarChart, BarGroup, Paragraph, Wrap},
    },
};

pub(super) fn draw(app: &mut Playground, frame: &mut Frame) {
    let theme = app.theme;
    app.router.current_mut().state.focus.clear_areas();
    app.input_regions = app.input_config.regions_for(&app.example, frame.area());
    let areas = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(4),
        Constraint::Length(1),
    ])
    .split(app.input_regions.screen_content());
    let catalog = app.catalog();
    let title = match app.router.ancestry(&catalog) {
        Ok(routes) => std::iter::once("UI playground".to_owned())
            .chain(routes.iter().map(|route| catalog.route_title(route)))
            .collect::<Vec<_>>()
            .join(" / "),
        Err(error) => format!("UI playground / {error}"),
    };
    frame.render_widget(
        Paragraph::new(theme.line(title, Role::Strong)),
        Rect {
            height: areas[0].height.min(1),
            ..areas[0]
        },
    );
    app.screen_navigation.render(
        frame,
        Rect {
            y: areas[0].y.saturating_add(1),
            height: areas[0].height.saturating_sub(1).min(1),
            ..areas[0]
        },
        app.router.current().route(),
        app.overlays.is_empty() && app.context().mode == Mode::Normal,
        theme,
    );
    match app.router.current().state.screen {
        Screen::Examples => draw_records(app, frame, areas[1]),
        Screen::Record { .. } => draw_record_page(app, frame, areas[1]),
        Screen::Edit(_) => {
            let page = &mut app.router.current_mut().state;
            if let Screen::Edit(edit) = &mut page.screen {
                edit.render(
                    frame,
                    areas[1],
                    &mut page.focus,
                    app.overlays.is_empty(),
                    theme,
                    &mut app.input_regions,
                );
            }
        }
    }
    frame.render_widget(
        Paragraph::new(theme.line(app.context().mode.label(), Role::Muted)),
        areas[2],
    );
    let len = app.overlays.len();
    for (i, overlay) in app.overlays.iter_mut().enumerate() {
        draw_overlay(
            frame,
            overlay,
            &mut app.router.current_mut().state.focus,
            &app.state.records,
            &mut app.input_regions,
            theme,
            i + 1 == len,
        );
    }
    if let Some(filter) = &mut app.filter {
        let placement = app
            .input_config
            .placement_for_pane(&app.example, filter.origin);
        filter.area = InputLine {
            title: "Filter · Enter keep · Esc restore",
            prefix: "/ ",
            presentation: placement.presentation,
            active: true,
        }
        .render(
            frame,
            app.input_regions.bounds(placement.scope, filter.origin),
            &filter.session.input,
            theme,
        );
    }
    let hints = app.keys.hints(&app.keymap, app.context(), Instant::now());
    pane::key_hints(frame, &hints, theme);
    if !app.keys.pending_label().is_empty() {
        let value = app.keys.pending_label();
        let width = (value.len() as u16).min(frame.area().width);
        frame.render_widget(
            Paragraph::new(theme.line(value, Role::Keybind)),
            Rect::new(
                frame.area().right().saturating_sub(width),
                frame.area().bottom().saturating_sub(1),
                width,
                1,
            ),
        );
    }
}
fn draw_overlay(
    frame: &mut Frame,
    overlay: &mut Overlay,
    focus: &mut Focus,
    records: &[Record],
    input_regions: &mut InputRegions,
    theme: Theme,
    active: bool,
) {
    match overlay {
        #[cfg(feature = "period-picker")]
        Overlay::Period(picker) => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 64,
                    height: 16,
                },
            );
            picker.render(frame, area, theme);
        }
        Overlay::Record { id, scroll } => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 90,
                    height: 22,
                },
            );
            let inner = Pane::new("Floating record details")
                .focused(active)
                .controls(theme.hint_line(&[("Enter", "open as screen"), ("h / Esc", "close")]))
                .render(frame, area, theme);
            focus.set_area(FLOATING_RECORD, area);
            let inner = input_regions.bordered_pane_content(&[FLOATING_RECORD], area, inner);
            draw_record(frame, inner, &records[*id], scroll, theme);
        }
        Overlay::Picker {
            picker,
            purpose,
            table,
            placement,
            origin,
            screen_commands,
            preview_scroll,
            preview_for,
            commands,
        } => {
            let title = if let Some(error) = commands.as_ref().and_then(|menu| menu.error.as_ref())
            {
                format!("Commands · {error}")
            } else if myr::commands::arguments(picker.query.value(), "goto").is_some() {
                "Goto · destinations".into()
            } else {
                match purpose {
                    Purpose::Find => "Find records".into(),
                    Purpose::Command if *screen_commands => "Screen commands".into(),
                    Purpose::Command => format!("Commands · {}", origin.0),
                }
            };
            let completing_destination = commands.is_some()
                && myr::commands::arguments(picker.query.value(), "goto").is_some();
            let hint = if completing_destination {
                theme.hint_line(&[
                    ("↑↓", "choose"),
                    ("Tab", "complete"),
                    ("Enter", "open"),
                    ("Esc", "cancel"),
                ])
            } else {
                theme.hint_line(match (purpose, placement.presentation) {
                    (
                        Purpose::Command,
                        InputPresentation::Reserved
                        | InputPresentation::BottomBorder
                        | InputPresentation::Overlay(OverlayStyle::Bottom),
                    ) => &[("↑↓/Tab", ""), ("Enter", "run"), ("Esc", "cancel")],
                    (Purpose::Command, InputPresentation::Overlay(OverlayStyle::Floating)) => &[
                        ("Ctrl-j/k", "results"),
                        ("Tab", "panes"),
                        ("Enter", "run"),
                        ("Esc", "cancel"),
                    ],
                    _ => &[
                        ("Ctrl-j/k", "results"),
                        ("Tab", "panes"),
                        ("Enter", "choose"),
                        ("Esc", "normal/close"),
                    ],
                })
            };
            if *preview_for != picker.rows.current().copied() {
                preview_scroll.restore_offset(0);
                *preview_for = picker.rows.current().copied();
            }
            PickerView {
                title: &title,
                hint,
                prompt_title: "Search",
                prompt: PROMPT,
                results: RESULTS,
                preview: PICKER_PREVIEW,
                preview_scroll,
                presentation: placement.presentation,
                active,
            }
            .render(
                frame,
                input_regions.bounds(placement.scope, *origin),
                picker,
                table,
                focus,
                theme,
            );
        }
        Overlay::History {
            picker,
            table,
            entries,
        } => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 104,
                    height: entries.len().saturating_add(4).min(26) as u16,
                },
            );
            ChoiceListView {
                table,
                title: "History · newest first",
                pane: HISTORY,
                active,
            }
            .render(frame, area, picker, focus, input_regions, theme);
        }
        Overlay::Sort {
            picker,
            table,
            choices,
            ..
        } => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 48,
                    height: (choices.len().saturating_add(4)).min(16) as u16,
                },
            );
            ChoiceListView {
                table,
                title: "Sort by column",
                pane: SORT_OPTIONS,
                active,
            }
            .render(frame, area, picker, focus, input_regions, theme);
        }
        Overlay::Edit(edit) => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 94,
                    height: 28,
                },
            );
            edit.render(frame, area, focus, active, theme, input_regions);
        }
        Overlay::Help(help) => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 90,
                    height: 28,
                },
            );
            focus.set_area(HELP, area);
            let inner = Pane::new("Contextual help")
                .focused(active && focus.is_focused(HELP))
                .controls(Line::from(vec![
                    theme.span("/", Role::Keybind),
                    theme.span(" Filter: ", Role::Muted),
                    theme.span(
                        if help.query().is_empty() {
                            "—"
                        } else {
                            help.query()
                        },
                        Role::Muted,
                    ),
                ]))
                .render(frame, area, theme);
            let inner = input_regions.bordered_pane_content(&[HELP], area, inner);
            help.render(frame, inner, theme);
        }
        Overlay::Notice { title, message } => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 66,
                    height: 12,
                },
            );
            focus.set_area(NOTICE, area);
            let inner = Pane::new(title)
                .focused(active)
                .controls(Line::from(vec![
                    theme.span("Enter / Esc", Role::Keybind),
                    theme.span(" return · selection kept", Role::Muted),
                ]))
                .render(frame, area, theme);
            frame.render_widget(
                Paragraph::new(
                    message
                        .lines()
                        .map(|line| theme.line(line, Role::Text))
                        .collect::<Vec<_>>(),
                )
                .wrap(Wrap { trim: false }),
                inner,
            );
        }
        Overlay::Discard => {
            let area = pane::clear_overlay(
                frame,
                frame.area(),
                Placement::Center {
                    width: 60,
                    height: 6,
                },
            );
            focus.set_area(DISCARD, area);
            let inner = Pane::new("Discard this draft?").render(frame, area, theme);
            frame.render_widget(
                Paragraph::new(vec![
                    theme.line("Unsaved changes will be lost.", Role::Warning),
                    Line::default(),
                    theme.hint_line(&[("Enter", "discard"), ("Esc", "keep editing")]),
                ]),
                inner,
            );
        }
    }
}

fn record_lines(record: &Record, theme: Theme) -> Vec<Line<'static>> {
    let mut lines = vec![
        theme.line(&record.name, Role::Strong),
        theme.line(
            format!("{} · {} pages", record.kind, record.pages),
            Role::Muted,
        ),
        Line::default(),
    ];
    lines.extend(
        record
            .description
            .lines()
            .map(|line| theme.line(line, Role::Text)),
    );
    lines
}

fn draw_records(app: &mut Playground, frame: &mut Frame, area: Rect) {
    let theme = app.theme;
    let sections = if area.width >= 105 {
        Layout::horizontal([Constraint::Percentage(65), Constraint::Percentage(35)]).split(area)
    } else {
        Layout::vertical([Constraint::Percentage(65), Constraint::Percentage(35)]).split(area)
    };
    let details = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(if sections[1].height >= 16 { 7 } else { 0 }),
    ])
    .split(sections[1]);
    let focus = &mut app.router.current_mut().state.focus;
    focus.set_area(TABLE, sections[0]);
    focus.set_area(PREVIEW, details[0]);
    focus.set_area(CHART, details[1]);
    if app.overlays.is_empty() {
        focus.ensure_visible();
    }
    let controls = Line::from(vec![
        theme.span("/", Role::Keybind),
        theme.span(" Filter: ", Role::Muted),
        theme.span(
            if app.state.query.is_empty() {
                "—"
            } else {
                &app.state.query
            },
            Role::Text,
        ),
        theme.span("  ", Role::Muted),
        theme.span("s", Role::Keybind),
        theme.span(
            format!(
                " Sort: {}",
                app.state.table.sort_label(app.state.sort).unwrap()
            ),
            Role::Muted,
        ),
    ]);
    let records = Pane::from_definition(DEMO_PANES.get(TABLE))
        .focused(app.overlays.is_empty() && app.router.current_mut().state.focus.is_focused(TABLE))
        .controls(controls)
        .render(frame, sections[0], theme);
    let records = app
        .input_regions
        .bordered_pane_content(&[TABLE], sections[0], records);
    let rows = &app.state.rows;
    let position = if rows.ids().is_empty() {
        0
    } else {
        rows.cursor() + 1
    };
    let summary = format!(
        "Row {position}/{} · {} marked ({} hidden)",
        rows.ids().len(),
        rows.marked().len(),
        rows.hidden_marks(),
    );
    let regions = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(records);
    frame.render_widget(Paragraph::new(theme.line(summary, Role::Muted)), regions[1]);
    let records = regions[0];
    app.state.page_height = records.height.saturating_sub(4) as usize;
    let cursor_row = app.state.table.render(
        frame,
        records,
        &mut app.state.rows,
        app.overlays.is_empty() && app.router.current_mut().state.focus.is_focused(TABLE),
        theme,
    );
    pane::row_marker(frame, sections[0], cursor_row, theme);
    let preview = Pane::from_definition(DEMO_PANES.get(PREVIEW))
        .focused(app.overlays.is_empty() && app.router.current().state.focus.is_focused(PREVIEW))
        .render(frame, details[0], theme);
    let preview = app
        .input_regions
        .bordered_pane_content(&[PREVIEW], details[0], preview);
    if let Some(id) = app.state.rows.current() {
        let record = &app.state.records[*id];
        draw_record(frame, preview, record, &mut app.state.preview_scroll, theme);
    } else {
        frame.render_widget(Paragraph::new("No record selected"), preview);
    }
    if details[1].height > 0 {
        let chart = Pane::from_definition(DEMO_PANES.get(CHART))
            .focused(app.overlays.is_empty() && app.router.current().state.focus.is_focused(CHART))
            .render(frame, details[1], theme);
        let chart = app
            .input_regions
            .bordered_pane_content(&[CHART], details[1], chart);

        let bars: Vec<_> = ["Guide", "Notes", "Ref"]
            .iter()
            .zip(app.state.chart_totals)
            .map(|(label, value)| {
                Bar::default()
                    .label(Line::from(*label))
                    .value(value)
                    .style(theme.style(Role::Accent2))
                    .value_style(theme.style(Role::Strong))
            })
            .collect();
        frame.render_widget(
            BarChart::default()
                .bar_width(7)
                .bar_gap(2)
                .data(BarGroup::default().bars(&bars)),
            chart,
        );
    }
}

fn draw_record_page(app: &mut Playground, frame: &mut Frame, area: Rect) {
    let theme = app.theme;
    let page = &mut app.router.current_mut().state;
    let Screen::Record {
        id,
        scroll,
        related,
        query,
        table,
        sort,
        ..
    } = &mut page.screen
    else {
        return;
    };
    let parts = if area.width >= 105 {
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).split(area)
    } else {
        Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).split(area)
    };
    page.focus.set_area(DETAILS, parts[0]);
    page.focus.set_area(RELATED, parts[1]);
    let details = Pane::new("Text viewer")
        .focused(app.overlays.is_empty() && page.focus.is_focused(DETAILS))
        .render(frame, parts[0], theme);
    let details = app
        .input_regions
        .bordered_pane_content(&[DETAILS], parts[0], details);
    draw_record(frame, details, &app.state.records[*id], scroll, theme);
    let controls = Line::from(vec![
        theme.span("/", Role::Keybind),
        theme.span(" Filter: ", Role::Muted),
        theme.span(if query.is_empty() { "—" } else { query }, Role::Muted),
        theme.span(" · ", Role::Muted),
        theme.span("s", Role::Keybind),
        theme.span(
            format!(" Sort: {}", table.sort_label(*sort).unwrap()),
            Role::Muted,
        ),
    ]);
    let list = Pane::new("List")
        .focused(app.overlays.is_empty() && page.focus.is_focused(RELATED))
        .controls(controls)
        .render(frame, parts[1], theme);
    let list = app
        .input_regions
        .bordered_pane_content(&[RELATED], parts[1], list);
    app.state.page_height = list.height.saturating_sub(2) as usize;
    let cursor_row = table.render(
        frame,
        list,
        related,
        app.overlays.is_empty() && page.focus.is_focused(RELATED),
        theme,
    );
    pane::row_marker(frame, parts[1], cursor_row, theme);
}

fn draw_record(
    frame: &mut Frame,
    area: Rect,
    record: &Record,
    scroll: &mut ScrollState,
    theme: Theme,
) {
    scroll.render_text(frame, area, record_lines(record, theme), theme);
}
