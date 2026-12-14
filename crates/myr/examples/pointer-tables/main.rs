use myr::{
    Widget,
    button::{ActionButton, ActionPanel, ActionPanelMessage},
    crossterm::event::{Event, KeyEventKind},
    focus::{Focus, Kind, Mode, PaneId},
    interaction::{InputDispatcher, InputResult},
    keys::{Action, Binding, DefaultBindings, Key, Keymap},
    layout::{self, ConfigSession, ConfigView, PaneCatalog, PaneSpec, ResolvedScreen},
    pane::PaneHost,
    picker::{Item, Picker},
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        widgets::Paragraph,
    },
    table::{
        Column, Direction, SelectionEvent, SelectionTable, Table, TableOptions, TableSession,
        TableWidget,
    },
    terminal::{self, Application, MouseTracking},
    theme::{Role, Theme},
    widget::Event as WidgetEvent,
};
use std::{cell::Cell, collections::BTreeMap, error::Error, time::Instant};

const INSPECT: PaneId = PaneId("inspect");
const QUICK: PaneId = PaneId("quick");
const REFRESH: Action = Action::Custom("refreshJobs");
type Panel = ActionPanel<SelectionTable<u16>>;
type Message = ActionPanelMessage<SelectionEvent<u16>>;

#[derive(Default)]
struct Jobs {
    reversed: bool,
    formats: Cell<usize>,
    sort_keys: Cell<usize>,
}

impl Jobs {
    fn snapshot(&self, theme: Theme) -> (Table<u16>, Vec<Item<u16>>) {
        let items: Vec<Item<u16>> = (1..=24)
            .map(|id| Item::new(id, format!("Job {id:02}"), ""))
            .collect();
        let rows = items
            .iter()
            .map(|item| {
                let id = item.id;
                let ms = if self.reversed { 25 - id } else { id };
                (id, (item.label.clone(), ms))
            })
            .collect();
        let columns = vec![
            Column::text("Job (role)", |row: &(String, u16)| {
                self.formats.set(self.formats.get() + 1);
                row.0.clone().into()
            })
            .role(Role::Accent)
            .unsortable(),
            Column::value("ms (literal)", |row: &(String, u16)| {
                theme.line(row.1.to_string(), Role::Accent)
            })
            .sort_by(|row| {
                self.sort_keys.set(self.sort_keys.get() + 1);
                row.1
            })
            .default_sort(Direction::Ascending),
        ];
        (Table::new(columns, rows, None).unwrap(), items)
    }
}

fn panel(table: Table<u16>, items: Vec<Item<u16>>, quick: bool) -> Panel {
    let session = TableSession::new(table, Picker::new(items).unwrap()).unwrap();
    let mut content = TableWidget::new(session)
        .with_selection_events()
        .with_click_activation(quick)
        .with_hover_selection(quick);
    content.configure(&TableOptions {
        activate: true,
        ..Default::default()
    });
    let refresh = ActionButton::new("Refresh", REFRESH).shortcut(Key::char('r'));
    ActionPanel::new(content, vec![refresh])
}

struct App {
    jobs: Jobs,
    panels: BTreeMap<PaneId, Panel>,
    config: ConfigSession,
    screen: ResolvedScreen,
    host: PaneHost<()>,
    focus: Focus,
    input: InputDispatcher,
    size: Size,
    notice: String,
    quit: bool,
}

impl App {
    fn new(color: bool) -> Result<Self, Box<dyn Error>> {
        let spec = |id: PaneId| PaneSpec {
            name: id.0.to_owned().into(),
            id,
            kind: Kind::Rows,
            minimum: Size::new(30, 10),
            widget: Default::default(),
            defaults: Default::default(),
        };
        let catalog = PaneCatalog::new(vec![spec(INSPECT), spec(QUICK)])?;
        let source = "app { theme: 'slate', floatingOverlay: false }
            pane inspect { title: 'Inspect · click selects' }
            pane quick { title: 'Quick · hover and open' }
            screen home [inspect quick]";
        let definition = layout::parse("app.myr", source)?.application(&catalog)?;
        let settings = definition.resolve(&Default::default())?;
        let screen = settings.screen("home").unwrap().clone();
        let config = ConfigSession::new(definition, settings, None, color);
        let jobs = Jobs::default();
        let (table, items) = jobs.snapshot(config.theme());
        let bindings = Keymap::new(vec![
            Binding::new(vec![Key::char('t')], Action::Custom("theme"), "Theme"),
            Binding::new(vec![Key::char('q')], Action::Custom("quit"), "Quit"),
        ])?
        .with_defaults([DefaultBindings::PaneNavigation])?;
        Ok(Self {
            jobs,
            panels: BTreeMap::from([
                (INSPECT, panel(table.clone(), items.clone(), false)),
                (QUICK, panel(table, items, true)),
            ]),
            config,
            focus: Focus::new(screen.layout().panes(), INSPECT)?,
            screen,
            host: PaneHost::default(),
            input: InputDispatcher::new(bindings),
            size: Size::default(),
            notice: "Select a job".into(),
            quit: false,
        })
    }

    fn refresh(&mut self) {
        self.jobs.reversed = !self.jobs.reversed;
        let (table, items) = self.jobs.snapshot(self.config.theme());
        for panel in self.panels.values_mut() {
            panel
                .content
                .replace_items(table.clone(), items.clone())
                .unwrap();
        }
        self.notice = "Times refreshed".into();
    }

    fn dispatch(&mut self, event: WidgetEvent) -> Result<InputResult<Message>, String> {
        self.config
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                self.panels.get_mut(&id).unwrap()
            })
    }

    fn handle(&mut self, event: WidgetEvent) -> Result<bool, String> {
        let mut result = self.dispatch(event)?;
        let focus_changed = matches!(result, InputResult::Focus(..));
        if let InputResult::Focus(id, mouse) = result {
            if !self.host.focus_mut(&mut self.focus).focus_visible(id) {
                return Ok(false);
            }
            result = self.dispatch(WidgetEvent::Mouse(mouse))?;
        }
        match result {
            InputResult::Message(ActionPanelMessage::Content(change)) => {
                self.notice = match change {
                    SelectionEvent::Changed(Some(id)) => format!("Preview job {id:02}"),
                    SelectionEvent::Changed(None) => "No match".into(),
                    SelectionEvent::Activated(id) => format!("Opened job {id:02}"),
                };
            }
            InputResult::Message(ActionPanelMessage::Action(REFRESH)) => self.refresh(),
            InputResult::Action(action, count) => return Ok(self.action(action, count)),
            InputResult::Ignored => return Ok(focus_changed),
            _ => (),
        }
        Ok(true)
    }
}

impl Application for App {
    fn mouse_tracking(&self) -> MouseTracking {
        MouseTracking::Motion
    }

    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: &mut self.config,
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            input: &mut self.input,
            terminal: self.size,
        })
    }

    fn draw(&mut self, frame: &mut Frame) {
        let theme = self.config.theme();
        self.size = frame.area().as_size();
        let [body, status] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(frame.area());
        let panes = self
            .host
            .prepare(&self.screen, self.size, body, &mut self.focus);
        if panes.error().is_some() {
            frame.render_widget(Paragraph::new("Resize to at least 60 × 12"), body);
        }
        let entered = self.focus.context().mode != Mode::Pane;
        panes.draw(frame, theme, entered, |frame, pane| {
            let settings = self.screen.pane(pane.id).unwrap();
            if pane
                .draw_builtin(frame, settings, &mut self.config, None)
                .is_none()
            {
                pane.presentation
                    .pane(settings)
                    .with_widget(self.panels.get_mut(&pane.id).unwrap())
                    .draw(frame, pane.presentation.area, theme);
            }
        });
        let summary = format!(
            "{} · {} job formats · {} sort keys",
            self.notice,
            self.jobs.formats.get(),
            self.jobs.sort_keys.get()
        );
        let mut lines = vec![theme.line(summary, Role::Text)];
        let current = self.focus.context();
        if self.host.floating().is_none()
            && let Some(panel) = self.panels.get(&current.pane)
            && !panel.overlay_active()
            && InputDispatcher::context_for(current, panel).mode == Mode::Normal
        {
            lines.push(theme.hint_line(&[
                ("y", "copy"),
                ("r", "refresh"),
                ("t", "theme"),
                ("q", "quit"),
            ]));
        }
        frame.render_widget(Paragraph::new(lines), status);
    }

    fn event(&mut self, event: Event) -> bool {
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(key),
            Event::Mouse(mouse) => WidgetEvent::Mouse(mouse),
            Event::Paste(text) => WidgetEvent::Paste(text),
            Event::Resize(..) => return true,
            _ => return false,
        };
        self.handle(event).unwrap_or_else(|error| {
            self.notice = error;
            true
        })
    }

    fn action(&mut self, action: Action, _: usize) -> bool {
        if action == Action::Custom("quit") {
            self.quit = true;
            true
        } else {
            self.config.action(action)
        }
    }

    fn finished(&self) -> bool {
        self.quit
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    terminal::run(&mut App::new(std::env::var_os("NO_COLOR").is_none())?)?;
    Ok(())
}

#[cfg(test)]
mod tests;
