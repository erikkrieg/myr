use myr::table::Direction as SortDirection;
mod actions;
mod events;
mod model;
mod view;
mod worker;
use model::{Catalog, LoadCommands, Page, Route};
use myr::{
    button::Button,
    choice::{ChoiceDialog, ChoiceResult},
    commands::{Command, Commands},
    crossterm::event::Event,
    focus::{Context, Focus, Kind, Mode, PaneId, Target},
    form::{Field, Form},
    input::TextInput,
    interaction::{CommandDialog, CommandResult, FilterSession, history_choices},
    keys::{Action, Binding, Dispatch, Key, Keymap, KeymapOptions, Keys},
    loading::LoadingIndicator,
    logs::{LogEntry, LogView},
    navigation::HistoryEntryId,
    picker::{Item, Picker, fuzzy_matches},
    ratatui::Frame,
    request::{RefreshTarget, RequestSlot, Resource},
    screen::{Router, ScreenCatalog},
    selection::{Motion, Rows},
    table::{Column, Table},
    terminal::{self, Application},
    theme::{Role, Theme},
};
use std::{collections::BTreeMap, io, time::Instant};
use worker::{Job, Record, Reply, Worker};
const LIST: PaneId = PaneId("records");
const CONTEXT: PaneId = PaneId("context");
const NAME: PaneId = PaneId("name");
const SAVE: PaneId = PaneId("save");
const DIALOG: PaneId = PaneId("dialog");
enum Overlay {
    Logs(Box<LogView>),
    Commands(Box<CommandDialog<Route>>),
    Choices {
        dialog: Box<ChoiceDialog<usize>>,
        purpose: ChoicePurpose,
    },
}
enum ChoicePurpose {
    History(Vec<HistoryEntryId>),
    Discard,
    Help,
}
struct App {
    cache: BTreeMap<u8, Record>,
    router: Router<Route, Page>,
    worker: Worker,
    saves: RequestSlot<HistoryEntryId>,
    list: Picker<u8>,
    table: Table<u8>,
    focus: Focus,
    keys: Keys,
    keymap: Keymap,
    theme: Theme,
    filter: Option<FilterSession<Rows<u8>>>,
    overlay: Option<Overlay>,
    message: String,
    fail_save: bool,
    diagnostics: Vec<LogEntry>,
    started_at: Instant,
    animation_tick: Instant,
    quit: bool,
}
impl App {
    fn new(color: bool) -> Self {
        let theme = Theme::new(color);
        let cache: BTreeMap<_, _> = worker::records().into_iter().map(|r| (r.id, r)).collect();
        let router = Router::new(Route::List, &Catalog(&cache))
            .unwrap()
            .protect_history_with(Page::protected);
        let list = Picker::new(vec![]).unwrap();
        let table = Table::new(
            vec![Column::text("Name", |r: &String| r.clone().into()).unsortable()],
            vec![],
            None,
        )
        .unwrap();
        let mut bindings = Keymap::standard();
        bindings.retain(|b| !matches!(b.action, Action::Toggle | Action::Visual | Action::Sort));
        bindings.extend(myr::form::bindings(&[NAME, SAVE]));
        bindings.extend(myr::logs::bindings(DIALOG));
        for (key, name, desc) in [
            ('q', "quit", "Quit example"),
            ('e', "edit", "Edit the current record"),
            ('s', "save", "Save draft in the background"),
            ('c', "cancelLoad", "Cancel pending read"),
        ] {
            bindings.push(Binding::new(
                vec![Key::char(key)],
                Action::Custom(name),
                desc,
            ));
        }
        for pane in [LIST, CONTEXT] {
            bindings.push(
                Binding::new(
                    vec![Key::char('r')],
                    Action::Custom("refresh"),
                    "Reload data",
                )
                .pane(pane)
                .kind(Kind::Preview)
                .command_scope(myr::keys::CommandScope::Pane),
            );
        }
        let keymap = Keymap::with_options(
            bindings,
            KeymapOptions {
                counted_motions: false,
            },
        )
        .unwrap();
        let mut app = Self {
            cache,
            router,
            worker: Worker::start(),
            saves: RequestSlot::default(),
            list,
            table,
            focus: Focus::new(vec![Target::new(LIST, Kind::List)], LIST).unwrap(),
            keys: Keys::default(),
            keymap,
            theme,
            filter: None,
            overlay: None,
            message: "Synthetic records · saved in memory only".into(),
            fail_save: false,
            diagnostics: vec![],
            started_at: Instant::now(),
            animation_tick: Instant::now(),
            quit: false,
        };
        app.rebuild_list();
        app
    }
    fn rebuild_list(&mut self) {
        let query = self.list.query.clone();
        let rows = self.list.rows.clone();
        self.list = Picker::new(
            self.cache
                .values()
                .map(|r| Item::new(r.id, &r.name, ""))
                .collect(),
        )
        .unwrap();
        self.list.query = query;
        self.list.refresh();
        if let Some(id) = rows.current() {
            self.list.rows.select(id);
        }
        self.table = Table::new(
            vec![
                Column::value("ID", |r: &&Record| {
                    self.theme.line(r.id.to_string(), Role::Muted)
                })
                .sort_by(|r| r.id)
                .default_sort(SortDirection::Ascending),
                Column::text("Name", |r: &&Record| self.theme.line(&r.name, Role::Text))
                    .sort_by(|r| r.name.to_lowercase()),
                Column::value("Revision", |r: &&Record| {
                    self.theme.line(r.revision.to_string(), Role::Muted)
                })
                .sort_by(|r| r.revision),
            ],
            self.cache.values().map(|r| (r.id, r)).collect(),
            None,
        )
        .unwrap();
        self.table.sort(&mut self.list.rows, None).unwrap();
    }

    fn restore_focus(&mut self) {
        let targets = match &self.router.current().state {
            Page::Edit { form, .. } => form.targets(),
            Page::List => vec![Target::new(LIST, Kind::List)],
            _ => vec![
                Target::new(LIST, Kind::Preview),
                Target::new(CONTEXT, Kind::Preview),
            ],
        };
        let first = targets[0].id;
        self.focus = Focus::new(targets, first).unwrap();
        self.keys.reset();
        self.filter = None;
    }
    fn cancel_reads(&mut self) {
        if let Page::Record { data, context, .. } = &mut self.router.current_mut().state {
            data.cancel();
            context.cancel();
        }
    }
    fn start_reads(&mut self, target: RefreshTarget) {
        if let Page::Record { id, data, context } = &mut self.router.current_mut().state {
            self.message.clear();
            if target.includes(LIST) {
                let request = data.begin();
                if self
                    .worker
                    .send
                    .send(Job::Load { request, id: *id })
                    .is_err()
                {
                    data.complete(request, Err("Worker stopped".into()));
                }
            }
            if target.includes(CONTEXT) {
                let request = context.begin();
                if self
                    .worker
                    .send
                    .send(Job::Context { request, id: *id })
                    .is_err()
                {
                    context.complete(request, Err("Worker stopped".into()));
                }
            }
        }
    }
    fn navigate(&mut self, route: Route) {
        let origin = self.router.current_id();
        match self.router.goto(route, &Catalog(&self.cache)) {
            Ok(true) => {
                if let Some(screen) = self.router.screen_mut(origin)
                    && let Page::Record { data, context, .. } = &mut screen.state
                {
                    data.cancel();
                    context.cancel();
                }
                self.message.clear();
                self.restore_focus();
                self.start_reads(RefreshTarget::Screen);
            }
            Ok(false) => {}
            Err(e) => self.message = e,
        }
    }
    fn parent(&mut self) {
        if let Some(route) = Catalog(&self.cache).parent(self.router.current().route()) {
            self.navigate(route);
        }
    }
    fn save(&mut self) {
        if self.saves.pending().is_some() {
            return;
        }
        let Page::Edit {
            record,
            form,
            saving,
        } = &mut self.router.current_mut().state
        else {
            return;
        };
        let name = form.value(NAME).unwrap().trim();
        if name.is_empty() {
            self.message = "Name is required. Draft retained.".into();
            self.focus.focus(NAME);
            return;
        }
        if !form.is_dirty() {
            self.message = "No changes to save".into();
            return;
        }
        let mut record = record.clone();
        record.name = name.into();
        *saving = true;
        self.focus.set_mode(Mode::Normal);
        let request = self.saves.begin(self.router.current_id());
        let fail = std::mem::take(&mut self.fail_save);
        if self
            .worker
            .send
            .send(Job::Save {
                request,
                record,
                fail,
            })
            .is_err()
        {
            self.saves.cancel();
            if let Page::Edit { saving, .. } = &mut self.router.current_mut().state {
                *saving = false;
            }
            self.message = "Worker stopped; draft retained".into();
        } else {
            self.message =
                "Saving… You may navigate; the write stays attached to this visit.".into();
        }
    }
    fn update_saved(&mut self, record: Record) {
        self.cache.insert(record.id, record.clone());
        for screen in self.router.screens_mut() {
            match &mut screen.state {
                Page::Record { id, data, .. } if *id == record.id => data.replace(record.clone()),
                Page::Edit {
                    record: r,
                    form,
                    saving,
                } if r.id == record.id && !*saving && !form.is_dirty() => {
                    screen.state = Page::edit(record.clone())
                }
                _ => {}
            }
        }
        self.rebuild_list();
    }
    fn replies(&mut self) -> bool {
        let mut changed = false;
        while let Ok(reply) = self.worker.receive.try_recv() {
            let diagnostic = match &reply {
                Reply::Loaded(request, Err(error)) => Some(("record.load", request, error)),
                Reply::Context(request, Err(error)) => Some(("context.load", request, error)),
                Reply::Saved(request, Err(error)) => Some(("record.save", request, error)),
                _ => None,
            };
            if let Some((operation, request, message)) = diagnostic {
                self.diagnostics.insert(
                    0,
                    LogEntry {
                        id: format!("{operation}:{request:?}"),
                        timestamp: format!("Session +{}s", self.started_at.elapsed().as_secs()),
                        operation: operation.into(),
                        context: format!("Request {request:?}"),
                        message: message.clone(),
                        details: vec![],
                    },
                );
                self.diagnostics.truncate(100);
                if let Some(Overlay::Logs(view)) = &mut self.overlay {
                    changed |= view.update(self.diagnostics.clone(), None);
                }
            }
            match reply {
                Reply::Loaded(request, result) => {
                    let record = result.as_ref().ok().cloned();
                    for screen in self.router.screens_mut() {
                        if let Page::Record { data, .. } = &mut screen.state
                            && data.complete(request, result.clone())
                        {
                            changed = true;
                            if let Some(record) = &record {
                                self.cache.insert(record.id, record.clone());
                            }
                        }
                    }
                    if changed {
                        self.rebuild_list();
                    }
                }
                Reply::Context(request, result) => {
                    for screen in self.router.screens_mut() {
                        if let Page::Record { context, .. } = &mut screen.state {
                            changed |= context.complete(request, result.clone());
                        }
                    }
                }
                Reply::Saved(id, result) => {
                    let Some(visit) = self.saves.finish(id) else {
                        continue;
                    };
                    if let Some(screen) = self.router.screen_mut(visit) {
                        if let Page::Edit { saving, .. } = &mut screen.state {
                            *saving = false;
                        }
                        if let Ok(record) = &result {
                            screen.state = Page::edit(record.clone());
                        }
                    }
                    match result {
                        Ok(record) => {
                            self.message = format!("Saved revision {}", record.revision);
                            self.update_saved(record);
                        }
                        Err(e) => self.message = e,
                    }
                    changed = true;
                }
                Reply::Changed(record) => {
                    self.update_saved(record);
                    self.message = "Saved record changed remotely; dirty drafts retained".into();
                    changed = true;
                }
            }
        }
        changed
    }
}

fn main() -> io::Result<()> {
    let mut color = std::env::var_os("NO_COLOR").is_none();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--no-color" => color = false,
            "--help" | "-h" => {
                println!(
                    "Background UI example — synthetic, in-memory records

Usage: background [--no-color]

? keybindings · : commands
Birch loads slowly; Cedar fails its first load.
:failSave and :externalChange exercise failure/conflict handling.
:logs shows recent background failures in memory."
                );
                return Ok(());
            }
            _ => return Err(io::Error::other(format!("Unknown argument: {arg}"))),
        }
    }
    terminal::run(&mut App::new(color))
}
