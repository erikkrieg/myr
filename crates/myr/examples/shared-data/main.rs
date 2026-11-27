mod data;
mod model;
#[cfg(test)]
mod tests;
mod view;
mod worker;

use data::{Change, Data, Job, OperationId, Reply};
use model::{Query, Record};
use myr::{
    Widget,
    button::Button,
    crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers},
    focus::{Context, Kind, Mode, PaneId},
    form::{Field, Form, FormSession},
    keys::{Action, Keymap, Keys},
    navigation::HistoryEntryId,
    screen::Router,
    terminal::{self, Application},
    theme::Theme,
    widget::Event as WidgetEvent,
};
use std::{collections::BTreeMap, io, time::Instant};
use view::{Catalog, Page};
use worker::Worker;

const TABLE: PaneId = PaneId("projects");
const SUMMARY: PaneId = PaneId("summary");
const NAME: PaneId = PaneId("name");
const HOURS: PaneId = PaneId("hours");
const SAVE: PaneId = PaneId("save");

struct Draft {
    base: Record,
    form: FormSession,
    saving: bool,
    close_after_save: bool,
    message: String,
}
impl Draft {
    fn new(record: Record) -> Self {
        let form = Form::new(vec![
            Field::new(NAME, "name", &record.name),
            Field::new(HOURS, "hours", record.hours.to_string()),
        ])
        .unwrap()
        .with_submit(Button::new(SAVE, "save", 's').unwrap())
        .unwrap();
        Self {
            base: record,
            form: FormSession::new(form, SAVE, 's').unwrap(),
            saving: false,
            close_after_save: false,
            message: String::new(),
        }
    }
}

struct App {
    data: Data,
    worker: Worker,
    router: Router<Query, Page>,
    origins: BTreeMap<OperationId, HistoryEntryId>,
    editor: bool,
    help: bool,
    keys: Keys,
    keymap: Keymap,
    theme: Theme,
    animation: Instant,
    quit: bool,
    force_quit: bool,
}
impl App {
    fn new(color: bool) -> Self {
        let mut app = Self {
            data: Data::default(),
            worker: Worker::start(),
            router: Router::new(Query::All, &Catalog)
                .unwrap()
                .protect_history_with(|page| {
                    page.draft
                        .as_ref()
                        .is_some_and(|d| d.saving || d.form.form.is_dirty())
                }),
            origins: BTreeMap::new(),
            editor: false,
            help: false,
            keys: Keys::default(),
            keymap: Keymap::new(Keymap::standard()).unwrap(),
            theme: Theme::new(color),
            animation: Instant::now(),
            quit: false,
            force_quit: false,
        };
        app.ensure_loaded();
        app
    }
    fn query(&self) -> Query {
        *self.router.current().route()
    }
    fn submit(&mut self, job: Job) {
        if let Err(reply) = self.worker.submit(job) {
            self.complete(reply);
        }
    }
    fn refresh(&mut self) {
        if let Some(job) = self.data.refresh(self.query()) {
            self.submit(job);
        }
    }
    fn ensure_loaded(&mut self) {
        let resource = &self.data.queries[&self.query()];
        if resource.value().is_none() && resource.error().is_none() {
            self.refresh();
        }
    }
    fn navigate(&mut self, query: Query) {
        if self.router.goto(query, &Catalog).is_ok() {
            self.editor = false;
            self.keys.reset();
            self.project();
            self.ensure_loaded();
        }
    }
    fn project(&mut self) {
        for screen in self.router.screens_mut() {
            if let Some(report) = self.data.queries[screen.route()].value() {
                screen.state.project(report, self.theme);
            }
        }
    }
    fn edit(&mut self) {
        let record = self
            .router
            .current()
            .state
            .table
            .picker
            .rows
            .current()
            .and_then(|id| {
                self.data.queries[&self.query()]
                    .value()?
                    .records
                    .iter()
                    .find(|r| r.id == *id)
            })
            .cloned();
        if let Some(record) = record {
            let draft = &mut self.router.current_mut().state.draft;
            if draft
                .as_ref()
                .is_none_or(|d| !d.saving && !d.form.form.is_dirty() && d.base.id != record.id)
            {
                *draft = Some(Draft::new(record));
            }
        }
        self.editor = self.router.current().state.draft.is_some();
    }
    fn save(&mut self, close: bool) {
        let Some(draft) = self.router.current_mut().state.draft.as_mut() else {
            return;
        };
        if draft.saving {
            return;
        }
        let mut record = draft.base.clone();
        record.name = draft.form.form.value(NAME).unwrap().to_owned();
        let Ok(hours) = draft.form.form.value(HOURS).unwrap().parse() else {
            draft.message = "Hours must be a whole number. Draft retained.".into();
            return;
        };
        record.hours = hours;
        match self.data.save(record) {
            Ok(job) => {
                let Job::Save { operation, .. } = &job else {
                    unreachable!()
                };
                draft.saving = true;
                draft.close_after_save = close;
                draft.message = "Saving; you can close this pane or visit another screen.".into();
                self.origins.insert(*operation, self.router.current_id());
                self.submit(job);
            }
            Err(error) => draft.message = error,
        }
    }
    fn complete(&mut self, reply: Reply) -> bool {
        // Publish to application data before looking for the originating draft.
        let Some(change) = self.data.complete(reply) else {
            return false;
        };
        match change {
            Change::Read(query) => {
                if query == self.query() {
                    self.project();
                }
            }
            Change::Saved(operation, result) => {
                if let Some(visit) = self.origins.remove(&operation)
                    && let Some(screen) = self.router.screen_mut(visit)
                    && let Some(draft) = &mut screen.state.draft
                {
                    draft.saving = false;
                    match &result {
                        Ok(saved) => {
                            let close = draft.close_after_save;
                            *draft = Draft::new(saved.record.clone());
                            draft.message = format!("Saved revision {}", saved.record.revision);
                            if close && self.router.current_id() == visit {
                                self.editor = false;
                            }
                        }
                        Err(error) => draft.message = error.clone(),
                    }
                }
                if let Ok(saved) = result {
                    for screen in self.router.screens_mut() {
                        if let Some(draft) = &mut screen.state.draft
                            && draft.base.id == saved.record.id
                            && !draft.saving
                            && !draft.form.form.is_dirty()
                        {
                            let message = draft.message.clone();
                            *draft = Draft::new(saved.record.clone());
                            draft.message = message;
                        }
                    }
                }
                self.project();
                self.ensure_loaded();
            }
        }
        true
    }
}
impl Application for App {
    fn draw(&mut self, frame: &mut myr::ratatui::Frame) {
        view::draw(self, frame);
    }
    fn event(&mut self, event: Event) -> bool {
        if let Event::Paste(text) = event {
            if self.editor {
                let draft = self.router.current_mut().state.draft.as_mut().unwrap();
                if !draft.saving {
                    draft.form.paste(&text);
                }
            } else {
                self.router
                    .current_mut()
                    .state
                    .table
                    .event(WidgetEvent::Paste(text), Instant::now());
            }
            return true;
        }
        let Event::Key(key) = event else {
            return matches!(event, Event::Resize(..));
        };
        if key.kind == KeyEventKind::Release {
            return false;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.force_quit = true;
            return true;
        }
        if self.help {
            self.help = false;
            return true;
        }
        let mode = if self.editor {
            self.router
                .current()
                .state
                .draft
                .as_ref()
                .unwrap()
                .form
                .mode()
        } else {
            self.router.current().state.table.mode()
        };
        if mode == Mode::Normal {
            match key.code {
                KeyCode::Char('1') => {
                    self.navigate(Query::All);
                    return true;
                }
                KeyCode::Char('2') => {
                    self.navigate(Query::Priority);
                    return true;
                }
                KeyCode::Char('b') => {
                    self.router.back();
                    self.editor = false;
                    self.project();
                    self.ensure_loaded();
                    return true;
                }
                KeyCode::Char('?') => {
                    self.help = true;
                    return true;
                }
                KeyCode::Char('q') => {
                    self.quit = true;
                    return true;
                }
                _ => (),
            }
        }
        if self.editor {
            if mode == Mode::Normal && key.code == KeyCode::Esc {
                self.editor = false;
                return true;
            }
            if mode == Mode::Normal && key.code == KeyCode::Char('D') {
                if !self.router.current().state.draft.as_ref().unwrap().saving {
                    self.router.current_mut().state.draft = None;
                    self.editor = false;
                }
                return true;
            }
            let draft = self.router.current_mut().state.draft.as_mut().unwrap();
            if !draft.saving
                && let Some(action @ (Action::Save | Action::SaveClose | Action::Custom("submit"))) =
                    draft.form.key(key, Instant::now())
            {
                self.save(action == Action::SaveClose);
            }
        } else {
            if mode == Mode::Normal {
                match key.code {
                    KeyCode::Tab => {
                        let page = &mut self.router.current_mut().state;
                        page.focus = if page.focus == TABLE { SUMMARY } else { TABLE };
                        return true;
                    }
                    KeyCode::Char('r') => {
                        self.refresh();
                        return true;
                    }
                    KeyCode::Char('e') | KeyCode::Enter => {
                        self.edit();
                        return true;
                    }
                    _ => (),
                }
            }
            let page = &mut self.router.current_mut().state;
            let context = Context {
                pane: page.focus,
                kind: if page.focus == TABLE {
                    Kind::Rows
                } else {
                    Kind::Preview
                },
                mode,
            };
            let dispatch = self.keys.feed(&self.keymap, context, key, Instant::now());
            if let Some(event) = WidgetEvent::from_dispatch(dispatch) {
                if page.focus == TABLE {
                    page.table.event(event, Instant::now());
                } else {
                    myr::text::TextView::new(&[], &mut page.summary).event(event, Instant::now());
                }
            }
        }
        true
    }
    fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while let Ok(reply) = self.worker.receive.try_recv() {
            changed |= self.complete(reply);
        }
        if self.data.queries[&self.query()].loading()
            && now.saturating_duration_since(self.animation)
                >= myr::loading::LoadingIndicator::INTERVAL
        {
            self.animation = now;
            changed = true;
        }
        changed
    }
    fn finished(&self) -> bool {
        self.force_quit || (self.quit && !self.data.saving())
    }
}
fn main() -> io::Result<()> {
    let color =
        std::env::var_os("NO_COLOR").is_none() && !std::env::args().any(|a| a == "--no-color");
    terminal::run(&mut App::new(color))
}
