mod people;

use myr::{
    Widget,
    actions::{ActionCatalog, hints},
    focus::{Kind, PaneId},
    form::{self, FormSettings},
    keys::Action,
    layout::{
        self, Configuration, PaneCatalog, PaneControls, PaneSpec, PaneWidgets, ResolvedScreen,
        ScreenSession, ScreenSetup,
    },
    render::{Frame, Paragraph, Size},
    table::TableOptions,
    terminal::{self, AppSession, Application, ConfiguredApplication, Reloadable},
    widget::{View, WidgetRef},
};
use people::Directory;
use std::{error::Error, path::PathBuf};

const PEOPLE: PaneId = PaneId("people");
const DETAILS: PaneId = PaneId("details");
const HELP: PaneId = PaneId("help");
const COMMANDS: PaneId = PaneId("commands");

fn definition() -> Result<layout::ApplicationDefinition, layout::Error> {
    let minimum = Size::new(26, 9);
    let table = TableOptions {
        activate: true,
        sorting: false,
        ..Default::default()
    };
    let catalog = PaneCatalog::with_utilities(
        HELP,
        COMMANDS,
        [
            PaneSpec::new(PEOPLE, Kind::Rows, minimum).with_settings(table.filter_sort_settings()),
            PaneSpec::new(DETAILS, Kind::Input, minimum)
                .with_settings(FormSettings::layout_settings()),
        ],
    )?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&catalog)
}

fn setup(_: &ResolvedScreen, has_path: bool) -> Result<ScreenSetup, String> {
    ScreenSetup::standard(ActionCatalog::configured(has_path))
}

enum Message {
    OpenDetails,
    Form(Action),
}

impl PaneWidgets for Directory {
    type Message = Message;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            PEOPLE => WidgetRef::new(&mut self.table, |_| Message::OpenDetails),
            DETAILS => match self.current_note() {
                Some(note) => WidgetRef::new(note, Message::Form).configure_on_select(),
                None => WidgetRef::direct(NoSelection),
            },
            _ => unreachable!("Myr owns the utility panes"),
        }
    }
}

struct NoSelection;

impl Widget for NoSelection {
    type Message = Message;
    type Settings = FormSettings;

    fn configure(&mut self, _: &FormSettings) {}

    fn render(&mut self, frame: &mut Frame, view: View) {
        frame.render_widget(Paragraph::new("No matching person"), view.area);
    }
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    directory: Directory,
}

impl App {
    fn new(path: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let (ui, screens) = AppSession::start(definition()?, path, HELP, COMMANDS, setup)?;
        Ok(Self {
            ui,
            screens,
            directory: Directory::new()?,
        })
    }
}

impl ConfiguredApplication for App {
    type Message = Message;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Message>> {
        self.ui
            .screen_controls(&mut self.screens, "Directory", &mut self.directory)
    }

    fn render(&mut self, frame: &mut Frame) {
        self.draw_screen(frame, &[], |app, context, actions, width| {
            if let Some(line) = app.ui.error_line(None) {
                return line;
            }
            let mode = app.screens.input.mode_label(context);
            let local = [(Action::Accept, "open"), hints::FILTER, hints::HELP];
            let row = app.ui.standard_hints(context).unwrap_or(&local);
            actions.hint_line(app.theme(), width, mode, row)
        });
    }

    fn message(&mut self, message: Message) {
        match message {
            Message::OpenDetails => self.focus_pane(DETAILS),
            Message::Form(action @ (form::SUBMIT | Action::Save | Action::SaveClose)) => {
                if let Some(note) = self.directory.current_note() {
                    note.form.mark_saved();
                    if action == Action::SaveClose {
                        self.ui.finish();
                    }
                }
            }
            Message::Form(_) => {}
        }
    }

    fn tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Disabled
    }
}

impl Reloadable for App {
    fn reconfigure(&mut self, candidate: &Configuration) -> Result<(), String> {
        self.ui
            .reload_screen(&mut self.screens, candidate, setup, &mut self.directory)
    }

    fn config_result(&mut self, result: Result<Configuration, layout::Error>) {
        let error = result
            .map_err(|e| format!("{}:{}: {}", e.source.line, e.source.column, e.message))
            .and_then(|candidate| self.apply_config(candidate))
            .err();
        self.set_error(error.map(|message| format!("Config error: {message}")));
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    terminal::run_configured(&mut App::new(path)?)?;
    Ok(())
}
