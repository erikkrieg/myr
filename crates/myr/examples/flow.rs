use myr::{
    crossterm::event::{Event, KeyEventKind},
    flow::{Flow, Node, Summary},
    focus::{Focus, Kind, Mode, PaneId},
    interaction::{InputDispatcher, InputResult},
    keys::{Action, Binding, Key, Keymap},
    layout::{self, ConfigSession, ConfigView, Overrides, PaneCatalog, PaneSpec, ResolvedScreen},
    pane::PaneHost,
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        widgets::Paragraph,
    },
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use std::{error::Error, time::Instant};

#[path = "flow/irrigation.rs"]
mod irrigation;
#[path = "flow/probe.rs"]
mod probe;

const FLOW: PaneId = PaneId("flow");

struct App<Id> {
    title: &'static str,
    flow: Flow<Id>,
    open: fn(Id) -> String,
    config: ConfigSession,
    screen: ResolvedScreen,
    host: PaneHost<()>,
    focus: Focus,
    input: InputDispatcher,
    terminal: Size,
    notice: String,
    quit: bool,
}

impl App<&'static str> {
    fn processing() -> Result<Self, Box<dyn Error>> {
        let flow = Flow::new(
            Summary::new(
                "Processing",
                vec![
                    "1,200 received".into(),
                    "60 rejected at intake".into(),
                    "930 completed".into(),
                    "210 queued".into(),
                ],
            )
            .pool_caption("Accepted", "1,140 jobs"),
            vec![
                Node::new("web", "Web requests", "900 jobs", Some(900.0))
                    .children(vec![
                        Node::new("api", "API", "650 jobs", Some(650.0)),
                        Node::new("console", "Console", "250 jobs", Some(250.0)),
                    ])
                    .split_out(
                        Some(840.0),
                        vec![Node::new("rejected", "Rejected", "60 jobs", Some(60.0))],
                    ),
                Node::new("batch", "Batch uploads", "300 jobs", Some(300.0)),
            ],
            vec![
                Node::new("completed", "Completed", "930 jobs", Some(930.0))
                    .value_role(Role::Positive)
                    .children(vec![
                        Node::new("local", "Local", "700 jobs", Some(700.0)),
                        Node::new("remote", "Remote", "230 jobs", Some(230.0)),
                    ]),
                Node::new("queued", "Queued", "210 jobs", Some(210.0)),
                Node::new("external", "External backlog", "?", None).value_role(Role::Warning),
                Node::new("failed", "Failed", "0 jobs", Some(0.0)),
            ],
        )?;
        Self::new("Myr / Flow · processing jobs", flow, |id| {
            format!("Opened {id}")
        })
    }
}

impl<Id> App<Id> {
    fn new(
        title: &'static str,
        flow: Flow<Id>,
        open: fn(Id) -> String,
    ) -> Result<Self, Box<dyn Error>> {
        let catalog = PaneCatalog::new(vec![PaneSpec {
            name: "flow".to_owned().into(),
            id: FLOW,
            kind: Kind::List,
            minimum: Size::new(20, 8),
            widget: Default::default(),
            defaults: Default::default(),
        }])?;
        let definition =
            layout::parse("flow/app.myr", "app { theme: 'slate' }\nscreen home [flow]")?
                .application(&catalog)?;
        let configuration = definition.resolve(&Overrides::default())?;
        let screen = configuration
            .screen("home")
            .ok_or("Missing home screen")?
            .clone();
        let focus = Focus::new(screen.layout().panes(), FLOW)?;
        let config = ConfigSession::new(
            definition,
            configuration,
            None,
            std::env::var_os("NO_COLOR").is_none(),
        );
        let keymap = Keymap::new(vec![
            Binding::new(vec![Key::ctrl('c')], Action::Custom("quit"), "Quit").modes(&[
                Mode::Normal,
                Mode::Filter,
                Mode::Pane,
            ]),
            Binding::new(vec![Key::char('q')], Action::Custom("quit"), "Quit"),
            Binding::new(vec![Key::char('h')], Action::Parent, "Back"),
        ])?;
        Ok(Self {
            title,
            flow,
            open,
            config,
            screen,
            host: PaneHost::default(),
            focus,
            input: InputDispatcher::new(keymap),
            terminal: Size::default(),
            notice: "Enter opens the focused node".into(),
            quit: false,
        })
    }
}

impl<Id: Clone + Ord> Application for App<Id> {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: &mut self.config,
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: self.terminal,
            input: &mut self.input,
        })
    }
    fn theme(&self) -> Theme {
        self.config.theme()
    }
    fn draw(&mut self, frame: &mut Frame) {
        let theme = self.theme();
        self.terminal = frame.area().as_size();
        let [header, content, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(frame.area());
        frame.render_widget(Paragraph::new(theme.line(self.title, Role::Strong)), header);
        let prepared = self
            .host
            .prepare(&self.screen, self.terminal, content, &mut self.focus);
        if prepared.error().is_some() {
            frame.render_widget(Paragraph::new("Resize to at least 20 × 12"), content);
        }
        prepared.draw(frame, theme, true, |frame, pane| {
            let settings = self.screen.pane(pane.id).unwrap();
            if pane
                .draw_builtin(frame, settings, &mut self.config, None)
                .is_none()
            {
                pane.presentation
                    .pane(settings)
                    .with_widget(&mut self.flow)
                    .draw(frame, pane.presentation.area, theme);
            }
        });
        frame.render_widget(
            Paragraph::new(vec![
                theme.line(
                    "j/k move · ←/→ expand · Space toggle · Enter open · y copy · q quit",
                    Role::Muted,
                ),
                theme.line(&self.notice, Role::Text),
            ]),
            footer,
        );
    }
    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Resize(_, _) => return true,
            _ => return false,
        };
        match self
            .config
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |_| &mut self.flow)
        {
            Ok(InputResult::Message(id)) => self.notice = (self.open)(id),
            Ok(InputResult::Action(action, count)) => {
                self.action(action, count);
            }
            Ok(InputResult::Ignored) => return false,
            Err(error) => self.notice = error,
            _ => (),
        }
        true
    }
    fn action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::Custom("quit") => self.quit = true,
            Action::Parent => self.notice = "Back remains an application action".into(),
            _ => return self.config.action(action),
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

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        None => terminal::run(&mut App::processing()?)?,
        Some(mode @ ("--irrigation" | "--irrigation-large")) => {
            let flow = if mode == "--irrigation-large" {
                irrigation::expanded(true)?
            } else {
                irrigation::diagram(4)?.align_leaves_to_edges()
            };
            let mut app = App::new("Myr / Flow · irrigation", flow, |meter| {
                format!("Reading {meter:?}")
            })?;
            terminal::run(&mut app)?;
        }
        Some("--measure") => probe::run()?,
        _ => return Err("Expected --irrigation, --irrigation-large or --measure".into()),
    }
    Ok(())
}
