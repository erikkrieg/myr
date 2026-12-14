use super::*;
use model::Report;
use myr::{
    pane::{self, Footer, Pane, Placement},
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Constraint, Layout},
        text::Line,
        widgets::Paragraph,
    },
    screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId},
    scroll::ScrollState,
    table::{Column, Table, TableSession},
    text::TextView,
    theme::Role,
};

pub struct Page {
    pub table: TableSession<u16>,
    pub summary: ScrollState,
    pub focus: PaneId,
    pub draft: Option<Draft>,
}
fn projection(records: &[Record], theme: Theme) -> (Table<u16>, Picker<u16>) {
    let table = Table::new(
        vec![
            Column::text("Project", |r: &&Record| theme.line(&r.name, Role::Text)).unsortable(),
            Column::value("Hours", |r: &&Record| {
                theme.line(r.hours.to_string(), Role::Accent)
            })
            .unsortable(),
            Column::value("Revision", |r: &&Record| {
                theme.line(r.revision.to_string(), Role::Muted)
            })
            .unsortable(),
        ],
        records.iter().map(|r| (r.id, r)).collect(),
        None,
    )
    .unwrap();
    let picker = Picker::new(
        records
            .iter()
            .map(|r| Item::new(r.id, &r.name, ""))
            .collect(),
    )
    .unwrap();
    (table, picker)
}
impl Page {
    pub fn project(&mut self, report: &Report, theme: Theme) {
        let (table, mut picker) = projection(&report.records, theme);
        picker.query = self.table.picker.query.clone();
        picker.refresh();
        let visible = picker.rows.ids().to_vec();
        self.table.replace(table, picker, visible).unwrap();
    }
}
impl Route for Query {
    fn screen_id(&self) -> ScreenId {
        ScreenId(match self {
            Self::All => "all",
            Self::Priority => "priority",
        })
    }
}
pub struct Catalog;
impl ScreenCatalog for Catalog {
    type Route = Query;
    type State = Page;
    fn definitions(&self) -> &[ScreenDefinition] {
        const SCREENS: &[ScreenDefinition] = &[
            ScreenDefinition {
                id: ScreenId("all"),
                name: "all",
                description: "All projects",
                parameters: &[],
            },
            ScreenDefinition {
                id: ScreenId("priority"),
                name: "priority",
                description: "Priority projects",
                parameters: &[],
            },
        ];
        SCREENS
    }
    fn load(&self, _: &Query) -> Result<Page, String> {
        let (table, picker) = projection(&[], Theme::new(false));
        Ok(Page {
            table: TableSession::new(table, picker)?,
            summary: ScrollState::default(),
            focus: TABLE,
            draft: None,
        })
    }
    fn title(&self, route: &Query, _: &Page) -> String {
        route.title().into()
    }
    fn resolve(&self, input: &str, _: &Query) -> Result<Query, String> {
        match input {
            "all" => Ok(Query::All),
            "priority" => Ok(Query::Priority),
            _ => Err("Unknown screen".into()),
        }
    }
    fn complete(&self, _: &str, _: &Query) -> Vec<Destination<Query>> {
        vec![]
    }
}

pub fn draw(app: &mut App, frame: &mut Frame) {
    let theme = app.theme;
    let area = frame.area();
    if area.width < 60 || area.height < 18 {
        frame.render_widget(Paragraph::new("Resize to at least 60 × 18"), area);
        return;
    }
    let parts = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);
    let query = app.query();
    frame.render_widget(
        Paragraph::new(theme.line(
            format!(
                "Shared data / {}     1 All projects · 2 Priority projects",
                query.title()
            ),
            Role::Strong,
        )),
        parts[0],
    );
    let panes = if area.width >= 100 {
        Layout::horizontal([Constraint::Percentage(60), Constraint::Percentage(40)]).split(parts[1])
    } else {
        Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).split(parts[1])
    };
    let resource = &app.data.queries[&query];
    let forward = app.router.can_go_forward();
    let page = &mut app.router.current_mut().state;
    let active = !app.editor && !app.help;
    let report = resource.value();
    let status =
        || myr::loading::LoadStatus::for_resource(resource).map(|s| s.line(Instant::now(), theme));
    let mut table = Pane::new("projects")
        .focused(active && page.focus == TABLE)
        .controls(theme.line(
            format!("/ Filter: {} · r Refresh", page.table.picker.query.value()),
            Role::Muted,
        ))
        .footer(Footer::new(format!(
            "{} projects · snapshot {}",
            report.map_or(0, |r| r.records.len()),
            report.map_or(0, |r| r.revision)
        )));
    if let Some(status) = status() {
        table = table.title_right(status);
    }
    table
        .with_widget(&mut page.table)
        .draw(frame, panes[0], theme);
    if let Some(filter) = &page.table.filter {
        myr::input_area::InputLine {
            title: "Filter",
            prefix: "/ ",
            presentation: myr::input_area::InputPresentation::BottomBorder,
            active,
        }
        .render_on_border(frame, panes[0], &filter.input, theme);
    }
    let mut summary = Pane::new("summary")
        .focused(active && page.focus == SUMMARY)
        .controls(theme.line(
            format!("r Refresh · {} queries started", app.data.reads_started),
            Role::Muted,
        ));
    if let Some(status) = status() {
        summary = summary.title_right(status);
    }
    let mut lines = vec![];
    if let Some(report) = report {
        lines.push(theme.line(
            format!(
                "{} hours planned",
                report.records.iter().map(|r| u64::from(r.hours)).sum::<u64>()
            ),
            Role::Strong,
        ));
        lines.push(theme.line(format!("Shared snapshot {}", report.revision), Role::Muted));
        lines.push("".into());
        for record in &report.records {
            lines.push(theme.line(format!("{} · {}h", record.name, record.hours), Role::Text));
        }
    } else {
        lines.push(theme.line("Waiting for projects", Role::Muted));
    }
    if let Some(error) = resource.error() {
        lines.insert(0, theme.line(error, Role::Negative));
    }
    summary
        .with_widget(TextView::new(&lines, &mut page.summary))
        .draw(frame, panes[1], theme);
    let status = if let Some(error) = &app.navigation_error {
        if forward {
            Line::from(vec![
                theme.span("Draft protected · ", Role::Warning),
                theme.span("f", Role::Keybind),
                theme.span(" Forward to save or discard", Role::Text),
            ])
        } else {
            theme.line(error, Role::Warning)
        }
    } else {
        theme.line(
            if app.quit {
                "Waiting for pending saves before quitting"
            } else if app.data.saving() {
                "NORMAL · Saving in application service"
            } else if app.editor {
                page.draft.as_ref().unwrap().form.mode().label()
            } else {
                page.table.mode().label()
            },
            Role::Muted,
        )
    };
    frame.render_widget(Paragraph::new(status), parts[2]);
    if app.editor
        && let Some(draft) = &mut page.draft
    {
        let area = pane::clear_overlay(
            frame,
            area,
            Placement::Center {
                width: 72,
                height: 17,
            },
        );
        let state = if draft.pending.is_some() {
            "Saving"
        } else if draft.form.is_dirty() {
            "Unsaved changes"
        } else {
            "Saved"
        };
        Pane::new(&format!("edit project {}", draft.base.id))
            .focused(true)
            .title_right(theme.line(draft.form.mode().label(), Role::Muted))
            .controls(theme.line(
                format!("Base revision {} · {state}", draft.base.revision),
                Role::Muted,
            ))
            .footer(Footer::new(draft.message.clone()))
            .with_widget(&mut draft.form)
            .draw(frame, area, theme);
    }
    if app.help {
        let area = pane::clear_overlay(
            frame,
            area,
            Placement::Center {
                width: 72,
                height: 18,
            },
        );
        let body = Pane::new("help").focused(true).render(frame, area, theme);
        let mut lines = [
            ("Tab", "Focus projects / summary"),
            ("j/k", "Move in the focused widget"),
            ("/", "Filter projects locally"),
            ("r", "Refresh the shared query (either pane)"),
            ("e / Enter", "Edit the selected project"),
            ("1 / 2", "Visit All / Priority, even while saving"),
            ("b / f", "Back / Forward through retained visits"),
            ("Esc", "Hide the editor and keep its draft"),
            ("D", "Discard draft (editor, Normal mode)"),
            ("s / :w", "Save the draft"),
            ("q", "Quit after pending saves finish"),
            ("Ctrl-c", "Force quit this in-memory demo"),
        ]
        .into_iter()
        .map(|(key, label)| {
            Line::from(vec![
                theme.span(format!("{key:<10}"), Role::Keybind),
                theme.span(label, Role::Text),
            ])
        })
        .collect::<Vec<_>>();
        lines.push(Line::default());
        lines.push("Both panes read one app-owned report.".into());
        lines.push("Each history visit keeps its own view and draft.".into());
        frame.render_widget(Paragraph::new(lines), body);
    }
}
