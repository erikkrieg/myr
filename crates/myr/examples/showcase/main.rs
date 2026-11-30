use myr::{
    Widget,
    button::Button,
    commands::Command,
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind},
    focus::{Focus, Kind, Mode, PaneId},
    form::{Field, Form, FormSession, SelectInput, SelectOption},
    interaction::{CommandDialog, CommandResult},
    keys::{Action, Dispatch, Keymap, Keys},
    layout::{self, Overrides, PaneCatalog, PanePatch, PaneSpec, ResolvedScreen, WidgetSettings},
    logs::{LogEntry, LogPane},
    pane::{Footer, Pane, PaneHost},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Position, Rect, Size},
        text::Line,
        widgets::{Paragraph, Sparkline},
    },
    scroll::ScrollState,
    selection::Rows,
    table::{Column, Table},
    terminal::{self, Application},
    text::TextView,
    theme::{Role, Theme},
    widget::{Draw, Event as WidgetEvent},
};
use std::{error::Error, time::Instant};

const REQUESTS: PaneId = PaneId("requests");
const RESPONSE: PaneId = PaneId("response");
const LATENCY: PaneId = PaneId("latency");
const SETTINGS: PaneId = PaneId("settings");
const DIAGNOSTICS: PaneId = PaneId("diagnostics");
const ENVIRONMENT: PaneId = PaneId("environment");
const TIMEOUT: PaneId = PaneId("timeout");
const SAVE: PaneId = PaneId("save");
const PANES: myr::pane_hotkeys::PaneSet<5> = myr::pane_set![
    (REQUESTS, "requests", 'r'),
    (RESPONSE, "response body", 'o'),
    (LATENCY, "latency", 'a'),
    (SETTINGS, "request settings", 'e'),
    (DIAGNOSTICS, "diagnostics", 'd'),
];

#[derive(Clone, Copy)]
struct Request {
    method: &'static str,
    path: &'static str,
    status: u16,
    elapsed: u64,
}
const REQUEST_DATA: [Request; 8] = [
    Request {
        method: "GET",
        path: "/v1/projects",
        status: 200,
        elapsed: 42,
    },
    Request {
        method: "POST",
        path: "/v1/projects",
        status: 201,
        elapsed: 87,
    },
    Request {
        method: "GET",
        path: "/v1/projects/atlas",
        status: 200,
        elapsed: 31,
    },
    Request {
        method: "GET",
        path: "/v1/events",
        status: 200,
        elapsed: 64,
    },
    Request {
        method: "PATCH",
        path: "/v1/settings",
        status: 204,
        elapsed: 53,
    },
    Request {
        method: "GET",
        path: "/v1/archive",
        status: 404,
        elapsed: 18,
    },
    Request {
        method: "POST",
        path: "/v1/sessions",
        status: 429,
        elapsed: 96,
    },
    Request {
        method: "GET",
        path: "/health",
        status: 200,
        elapsed: 12,
    },
];

enum Overlay {
    Commands(Box<CommandDialog>),
}

struct App {
    config: layout::ConfigSession,
    access: PaneHost<()>,
    terminal_size: Size,
    overlay: Option<Overlay>,
    screen: ResolvedScreen,
    focus: Focus,
    keys: Keys,
    keymap: Keymap,
    input: myr::interaction::InputDispatcher,
    table: Table<usize>,
    rows: Rows<usize>,
    response: Vec<Line<'static>>,
    response_for: Option<usize>,
    scroll: ScrollState,
    form: FormSession,
    logs: LogPane,
    notice: String,
    response_theme: Theme,
    quit: bool,
}
impl App {
    fn new(user: &Overrides, path: Option<std::path::PathBuf>) -> Result<Self, Box<dyn Error>> {
        let mut panes = vec![];
        for (id, kind) in [
            (REQUESTS, Kind::Rows),
            (RESPONSE, Kind::Preview),
            (LATENCY, Kind::Display),
            (SETTINGS, Kind::Display),
        ] {
            panes.push(PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind,
                minimum: Size::new(24, 6),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            });
        }
        panes.push(LogPane::spec("diagnostics", DIAGNOSTICS));
        let catalog = PaneCatalog::new(panes)?;
        let definition =
            layout::parse("showcase/app.myr", include_str!("app.myr"))?.application(&catalog)?;
        let config = definition.resolve(user)?;
        let theme = config.theme(std::env::var_os("NO_COLOR").is_none());
        let screen = config
            .screen("workbench")
            .ok_or("Missing workbench screen")?
            .clone();
        let focus = Focus::new(screen.layout().panes(), REQUESTS)?;
        let mut bindings = Keymap::standard();
        bindings.retain(|b| {
            matches!(
                b.action,
                Action::Up
                    | Action::Down
                    | Action::First
                    | Action::Last
                    | Action::HalfUp
                    | Action::HalfDown
                    | Action::FocusNext
                    | Action::FocusPrevious
            )
        });
        bindings.extend(PANES.bindings());
        bindings.push(
            myr::keys::Binding::new(
                vec![myr::keys::Key::ctrl('c')],
                Action::Custom("quit"),
                "Quit",
            )
            .modes(&[
                Mode::Normal,
                Mode::Filter,
                Mode::Insert,
                Mode::Command,
                Mode::Pane,
            ]),
        );
        bindings.extend(
            myr::logs::bindings(DIAGNOSTICS)
                .into_iter()
                .filter(|b| b.action == Action::Filter),
        );
        let table = request_table();
        let form = FormSession::new(
            Form::new(vec![
                Field::select(
                    ENVIRONMENT,
                    "environment",
                    SelectInput::new(
                        vec![
                            SelectOption::new("sandbox", "Sandbox"),
                            SelectOption::new("staging", "Staging"),
                            SelectOption::new("local", "Local"),
                        ],
                        "sandbox",
                    )?,
                ),
                Field::new(TIMEOUT, "timeout (ms)", "2500"),
            ])?
            .with_submit(Button::new(SAVE, "save", 's')?)?,
            SAVE,
            's',
        )?;
        let mut logs = LogPane::new(vec![LogEntry {
            id: "rate-limit".into(),
            timestamp: "10:42:08".into(),
            operation: "sessions.create".into(),
            message: "429 · Rate limit reached".into(),
            details: vec!["Retry after 30 seconds".into()],
            ..Default::default()
        }]);
        screen
            .pane(DIAGNOSTICS)
            .unwrap()
            .widget
            .configure(&mut logs)?;
        let mut app = Self {
            config: layout::ConfigSession::new(definition, config, path, theme.color),
            access: PaneHost::default(),
            terminal_size: Size::default(),
            overlay: None,
            screen,
            focus,
            keys: Keys::default(),
            input: myr::interaction::InputDispatcher::new(Keymap::new(bindings.clone())?),
            keymap: Keymap::new(bindings)?,
            table,
            rows: Rows::new((0..REQUEST_DATA.len()).collect())?,
            response: vec![],
            response_for: None,
            scroll: ScrollState::default(),
            form,
            logs,
            notice: "Sandbox profile".into(),
            response_theme: theme,
            quit: false,
        };
        app.update_response();
        Ok(app)
    }
    fn update_response(&mut self) {
        let id = self.rows.current().copied();
        if self.response_for == id && self.response_theme == self.config.theme() {
            return;
        }
        if self.response_for != id {
            self.scroll = ScrollState::default();
        }
        self.response_for = id;
        self.response_theme = self.config.theme();
        if let Some(id) = id {
            let request = &REQUEST_DATA[id];
            let source = format!(
                r#"{{
  request: {{
    method: '{}',
    path: '{}',
  }},
  status: {},
  elapsed_ms: {},
  cached: false,
  data: {{
    project: 'atlas',
    region: 'eu-west',
    members: 12,
    features: [
      'search',
      'webhooks',
      'audit-log',
    ],
  }},
}}"#,
                request.method, request.path, request.status, request.elapsed
            );
            self.response = myr::json5::highlight(&source, self.config.theme());
        }
    }
    fn overlay_event(&mut self, event: WidgetEvent) {
        use myr::widget::Outcome;
        match &mut self.overlay {
            Some(Overlay::Commands(dialog)) => match dialog.event(event, Instant::now()) {
                Outcome::Message(CommandResult::Action(Action::Save | Action::SaveClose)) => {
                    self.overlay = None;
                    self.save();
                }
                Outcome::Message(CommandResult::Action(Action::Custom("quit"))) => self.quit = true,
                Outcome::Message(CommandResult::Action(action)) => {
                    self.overlay = None;
                    self.config.action(action);
                }
                Outcome::Message(CommandResult::Close) => self.overlay = None,
                _ => (),
            },
            None => (),
        }
    }
    fn save(&mut self) {
        if self
            .form
            .form
            .value(TIMEOUT)
            .and_then(|s| s.parse::<u32>().ok())
            .is_none_or(|n| n == 0)
        {
            self.notice = "Enter a positive timeout".into();
            return;
        }
        self.notice = format!(
            "Saved {} profile",
            self.form.form.value(ENVIRONMENT).unwrap()
        );
        self.form.form.mark_saved();
    }
    fn key(&mut self, key: myr::crossterm::event::KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        let current = self.focus.context().pane;
        let typing = (current == SETTINGS && self.form.mode().is_text())
            || (current == DIAGNOSTICS && self.logs.mode().is_text());
        if !typing {
            match key.code {
                KeyCode::Char(':') => {
                    let mut commands = vec![
                        Command::new("quit", "Quit example", Action::Custom("quit"))
                            .aliases(&["q"]),
                    ];
                    if current == SETTINGS {
                        commands.extend([
                            Command::new("write", "Save profile", Action::Save).aliases(&["w"]),
                            Command::new("wq", "Save profile", Action::SaveClose),
                        ]);
                    }
                    self.overlay = Some(Overlay::Commands(Box::new(CommandDialog::from_commands(
                        self.config
                            .actions(myr::actions::ActionCatalog::new(
                                commands.into_iter().map(Into::into).collect(),
                            ))
                            .commands()
                            .unwrap(),
                        self.config.theme(),
                    ))));
                    return;
                }
                KeyCode::Char('q') => {
                    self.quit = true;
                    return;
                }
                KeyCode::Tab | KeyCode::BackTab => {
                    self.focus.cycle(key.code == KeyCode::BackTab);
                    return;
                }
                _ => (),
            }
            if let Dispatch::Action(action, count) =
                self.keys
                    .feed(&self.keymap, self.focus.context(), key, Instant::now())
            {
                match action {
                    Action::FocusPane(id) => {
                        self.focus.focus_visible(id);
                        return;
                    }
                    _ if current == REQUESTS => {
                        self.table.view(&mut self.rows).event(
                            WidgetEvent::Action(action, count.unwrap_or(1)),
                            Instant::now(),
                        );
                    }
                    _ if current == RESPONSE => {
                        TextView::new(&self.response, &mut self.scroll).event(
                            WidgetEvent::Action(action, count.unwrap_or(1)),
                            Instant::now(),
                        );
                    }
                    _ if current == DIAGNOSTICS => {
                        self.logs.event(
                            WidgetEvent::Action(action, count.unwrap_or(1)),
                            Instant::now(),
                        );
                        return;
                    }
                    _ => (),
                }
            }
        }
        if current == SETTINGS {
            if matches!(
                self.form.key(key, Instant::now()),
                Some(Action::Save | Action::SaveClose | Action::Custom("submit"))
            ) {
                self.save();
            }
        } else if current == DIAGNOSTICS {
            self.logs.event(WidgetEvent::Key(key), Instant::now());
        }
        self.update_response();
    }
}
impl Application for App {
    fn configuration(&mut self) -> Option<layout::ConfigView<'_>> {
        if self.overlay.is_some() {
            return None;
        }
        Some(layout::ConfigView {
            session: &mut self.config,
            screen: &self.screen,
            host: &mut self.access,
            focus: &mut self.focus,
            terminal: self.terminal_size,
            input: &mut self.input,
        })
    }
    fn action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::Commands => self.key(KeyCode::Char(':').into()),
            Action::Custom("quit") => self.quit = true,
            Action::FocusPane(id) => {
                self.access.open(
                    id,
                    self.screen.layout(),
                    self.terminal_size,
                    &mut self.focus,
                );
            }
            _ => {
                self.config.action(action);
            }
        }
        true
    }
    fn theme(&self) -> Theme {
        self.config.theme()
    }
    fn draw(&mut self, frame: &mut Frame) {
        self.update_response();
        let theme = self.config.theme();
        let [header, content, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        self.terminal_size = frame.area().as_size();
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                theme.span("Myr", Role::Strong),
                theme.span(" / API workbench", Role::Muted),
            ])),
            header,
        );
        self.rows.clear_row_areas();
        let Ok(targets) = self.access.arrange(
            self.screen.layout(),
            frame.area().as_size(),
            content,
            &mut self.focus,
        ) else {
            frame.render_widget(
                Paragraph::new("Resize the terminal to show the workbench"),
                content,
            );
            return;
        };
        for target in targets {
            let settings = self.screen.pane(target.id).unwrap();
            let focused =
                self.overlay.is_none() && self.access.focus(&self.focus).is_focused(target.id);
            if self.config.draw_pane(
                frame,
                target.id,
                settings,
                myr::pane::Presentation {
                    area: target.area,
                    screen: frame.area(),
                    focused,
                    active: focused,
                    theme,
                },
            ) {
                continue;
            }
            let pane = Pane::from_definition(PANES.get(target.id))
                .with_title(&settings.title.value)
                .focused(
                    self.overlay.is_none() && self.access.focus(&self.focus).is_focused(target.id),
                );
            match target.id {
                REQUESTS => {
                    pane.controls(theme.line("Recent requests · sandbox", Role::Muted))
                        .footer(Footer::new(theme.line(
                            "8 requests   ·   6 successful   ·   2 to review",
                            Role::Muted,
                        )))
                        .with_widget(self.table.view(&mut self.rows))
                        .draw(frame, target.area, theme);
                }
                RESPONSE => {
                    let request = &REQUEST_DATA[*self.rows.current().unwrap()];
                    pane.title_right(theme.line(
                        format!("{} · {} ms", request.status, request.elapsed),
                        if request.status < 400 {
                            Role::Positive
                        } else {
                            Role::Negative
                        },
                    ))
                    .with_widget(TextView::new(&self.response, &mut self.scroll))
                    .draw(frame, target.area, theme);
                }
                SETTINGS => {
                    pane.footer(Footer::new(theme.line(&self.notice, Role::Muted)))
                        .with_widget(&mut self.form)
                        .draw(frame, target.area, theme);
                }
                DIAGNOSTICS => {
                    if let Some(controls) = self.logs.controls(theme) {
                        pane.controls(controls).with_widget(&mut self.logs).draw(
                            frame,
                            target.area,
                            theme,
                        );
                    }
                }
                LATENCY => {
                    pane.with_widget(Draw(|frame: &mut Frame, view: myr::widget::View| {
                        draw_latency(frame, view.area, theme)
                    }))
                    .draw(frame, target.area, theme);
                }
                _ => (),
            }
        }
        if let Some(id) = self.access.floating() {
            let settings = self.screen.pane(id).unwrap();
            let area = settings.floating.area(content);
            frame.render_widget(myr::ratatui::widgets::Clear, area);
            self.access.focus_mut(&mut self.focus).set_area(id, area);
            self.config.draw_pane(
                frame,
                id,
                settings,
                myr::pane::Presentation {
                    area,
                    screen: frame.area(),
                    focused: self.overlay.is_none(),
                    active: self.overlay.is_none(),
                    theme,
                },
            );
        }
        let mode = if self.focus.is_focused(SETTINGS) {
            self.form.mode()
        } else if self.focus.is_focused(DIAGNOSTICS) {
            self.logs.mode()
        } else {
            Mode::Normal
        };
        frame.render_widget(
            Paragraph::new(theme.line(mode.label(), Role::Muted)),
            footer,
        );
        match &mut self.overlay {
            Some(Overlay::Commands(dialog)) => {
                let area = myr::pane::clear_overlay(
                    frame,
                    frame.area(),
                    myr::pane::Placement::Center {
                        width: 68,
                        height: 12,
                    },
                );
                dialog.render(frame, area, theme);
            }
            None => (),
        }
    }
    fn event(&mut self, event: Event) -> bool {
        if self.overlay.is_some() {
            let input = match event {
                Event::Key(key)
                    if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL =>
                {
                    self.quit = true;
                    return true;
                }
                Event::Key(key) => Some(WidgetEvent::Key(key)),
                Event::Mouse(mouse) => Some(WidgetEvent::Mouse(mouse)),
                Event::Paste(text) => Some(WidgetEvent::Paste(text)),
                _ => None,
            };
            if let Some(input) = input {
                self.overlay_event(input);
            }
            return true;
        }
        match event {
            Event::Key(key) => self.key(key),
            Event::Paste(text) if self.focus.is_focused(SETTINGS) => self.form.paste(&text),
            Event::Paste(text) if self.focus.is_focused(DIAGNOSTICS) => {
                self.logs.event(WidgetEvent::Paste(text), Instant::now());
            }
            Event::Mouse(mouse) => {
                let pos = Position::new(mouse.column, mouse.row);
                if mouse.kind == MouseEventKind::Down(MouseButton::Left)
                    && let Some(id) = self.focus.target_at(pos)
                {
                    self.focus.focus_visible(id);
                    if id == REQUESTS
                        && let Some(id) = self.rows.row_at(pos).copied()
                    {
                        self.rows.select(&id);
                    }
                }
                if self.focus.target_at(pos) == Some(SETTINGS) {
                    if matches!(self.form.mouse(mouse), Some(Action::Custom("submit"))) {
                        self.save();
                    }
                } else if self.focus.target_at(pos) == Some(DIAGNOSTICS) {
                    self.logs.event(WidgetEvent::Mouse(mouse), Instant::now());
                } else if self.focus.target_at(pos) == Some(RESPONSE) {
                    TextView::new(&self.response, &mut self.scroll)
                        .event(WidgetEvent::Mouse(mouse), Instant::now());
                }
                self.update_response();
            }
            _ => (),
        }
        true
    }
    fn finished(&self) -> bool {
        self.quit
    }
    fn capture_mouse(&self) -> bool {
        true
    }
}
fn request_table() -> Table<usize> {
    Table::new(
        vec![
            Column::content("Method", |r: &Request| r.method.into())
                .role(Role::CodeKey)
                .unsortable(),
            Column::text("Endpoint", |r: &Request| r.path.into())
                .role(Role::Text)
                .unsortable(),
            Column::value("Status", |r: &Request| r.status.to_string().into())
                .role_by(|r| {
                    if r.status < 400 {
                        Role::Positive
                    } else {
                        Role::Warning
                    }
                })
                .unsortable(),
            Column::value("Time", |r: &Request| format!("{} ms", r.elapsed).into())
                .role(Role::Muted)
                .unsortable(),
        ],
        REQUEST_DATA.iter().copied().enumerate().collect(),
        None,
    )
    .expect("Static request rows")
}

fn draw_latency(frame: &mut Frame, area: Rect, theme: Theme) {
    let [summary, chart, labels, metrics] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Length(4),
        Constraint::Length(2),
        Constraint::Min(0),
    ])
    .areas(area);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            theme.span("42 ms", Role::Strong),
            theme.span("  median response", Role::Muted),
        ])),
        summary,
    );
    let samples = [
        18, 24, 21, 35, 28, 41, 56, 32, 26, 38, 42, 64, 91, 54, 36, 29, 42, 51, 37, 44, 62, 48, 32,
        42,
    ];
    frame.render_widget(
        Sparkline::default()
            .data(samples)
            .max(100)
            .style(theme.style(Role::Accent2)),
        chart,
    );
    frame.render_widget(
        Paragraph::new(theme.line("10:30                10:45", Role::Muted)),
        labels,
    );
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(vec![
                theme.span("GET    ", Role::CodeKey),
                theme.span(myr::chart::fraction_bar(0.8, 12), Role::Accent2),
                theme.span("  128", Role::Text),
            ]),
            Line::from(vec![
                theme.span("POST   ", Role::CodeKey),
                theme.span(myr::chart::fraction_bar(0.4, 12), Role::Accent2),
                theme.span("   64", Role::Text),
            ]),
            Line::from(vec![
                theme.span("PATCH  ", Role::CodeKey),
                theme.span(myr::chart::fraction_bar(0.15, 12), Role::Accent2),
                theme.span("   24", Role::Text),
            ]),
        ]),
        metrics,
    );
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mut config_path = None;
    let user = match args.next().as_deref() {
        None => Overrides::default(),
        Some("--user-config") => {
            let path = args.next().ok_or("--user-config requires a path")?;
            if args.next().is_some() {
                return Err("Unexpected argument after --user-config path".into());
            }
            config_path = Some(std::path::PathBuf::from(&path));
            layout::read(path)?.overrides.clone()
        }
        Some("--help" | "-h") => {
            println!("API workbench: showcase [--user-config PATH]");
            return Ok(());
        }
        Some(_) => return Err("Usage: showcase [--user-config PATH]".into()),
    };
    let mut app = App::new(&user, config_path)?;
    terminal::run(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend};
    #[test]
    fn configured_widgets_render_and_selection_updates_response() {
        let user = layout::parse("user.myr", "app {theme:'paper'}").unwrap();
        let mut app = App::new(&user.overrides, None).unwrap();
        assert_eq!(
            app.config.theme().palette(),
            myr::theme::BuiltinTheme::Paper.palette()
        );
        let mut terminal = Terminal::new(TestBackend::new(100, 38)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let output: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        for label in [
            "requests",
            "response body",
            "latency",
            "request settings",
            "diagnostics",
            "environment",
            "42 ms",
        ] {
            assert!(output.contains(label), "Missing {label}: {output}");
        }
        app.event(Event::Key(KeyCode::Char('j').into()));
        assert_eq!(app.rows.current(), Some(&1));
        assert!(
            app.response
                .iter()
                .any(|line| line.to_string().contains("201"))
        );
        app.event(Event::Key(KeyCode::Char('e').into()));
        assert!(app.focus.is_focused(SETTINGS));
        app.form.form.mark_saved();
        app.save();
        assert!(app.notice.contains("sandbox"));
        let mut small = Terminal::new(TestBackend::new(10, 5)).unwrap();
        small.draw(|f| app.draw(f)).unwrap();
        assert!(app.focus.target_at(Position::new(1, 3)).is_none());
    }
}
