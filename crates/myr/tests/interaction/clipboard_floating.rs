use super::*;
use myr::{
    crossterm::event::Event as TerminalEvent,
    interaction::{CommandDialog, UtilityPanes},
    layout::{self, ConfigSession, ConfigView, PaneCatalog, PaneSpec, ResolvedScreen},
    ratatui::{Frame, layout::Size, widgets::Paragraph},
    terminal::{self, Application},
};

const FILES: PaneId = PaneId("files");
const BOOKMARKS: PaneId = PaneId("bookmarks");
const COMMANDS: PaneId = PaneId("commands");
const SIZE: Size = Size::new(48, 14);

struct Browser {
    session: ConfigSession,
    screen: ResolvedScreen,
    focus: Focus,
    host: PaneHost<()>,
    input: InputDispatcher,
    utilities: UtilityPanes,
    bookmarks: TableWidget<u8>,
}

impl Browser {
    fn new() -> Self {
        let pane = |id: PaneId, kind| PaneSpec {
            name: id.0.to_owned().into(),
            id,
            kind,
            minimum: Size::new(1, 1),
            widget: Default::default(),
            defaults: Default::default(),
        };
        let catalog = PaneCatalog::new(vec![
            pane(FILES, Kind::Display),
            pane(BOOKMARKS, Kind::Rows),
            CommandDialog::<()>::spec("commands", COMMANDS),
        ])
        .unwrap();
        let definition = layout::parse(
            "browser.myr",
            "screen home {floating:['commands']} [files bookmarks] cols < 80 [files]
             screen other {floating:['bookmarks']} [files]",
        )
        .unwrap()
        .application(&catalog)
        .unwrap();
        let config = definition.resolve(&Default::default()).unwrap();
        let screen = config.screen("home").unwrap().clone();
        let session = ConfigSession::new(definition, config, None, false);
        let mut focus = Focus::new(screen.layout().panes(), FILES).unwrap();
        let mut host = PaneHost::default();
        assert!(host.open(BOOKMARKS, screen.layout(), SIZE, &mut focus));
        let mut bookmarks = table();
        let rows = &mut bookmarks.session.picker.rows;
        rows.mark(1);
        rows.mark(3);
        rows.set_visible(vec![2, 1]).unwrap();
        rows.select(&2);
        Self {
            utilities: UtilityPanes::new(PaneId("help"), COMMANDS, FILES, session.theme()).unwrap(),
            session,
            screen,
            focus,
            host,
            input: InputDispatcher::new(Keymap::new(vec![]).unwrap()),
            bookmarks,
        }
    }

    fn queue_yank(&mut self, terminal: &mut Terminal<TestBackend>) {
        assert!(terminal::dispatch(self, TerminalEvent::Key(key(':'))));
        assert_eq!(self.host.floating(), Some(COMMANDS));
        terminal.draw(|f| terminal::draw(self, f)).unwrap();
        assert!(terminal::dispatch(
            self,
            TerminalEvent::Paste("yank".into())
        ));
        let enter = TerminalEvent::Key(KeyCode::Enter.into());
        assert!(terminal::dispatch(self, enter));
        assert_eq!(self.host.floating(), Some(BOOKMARKS));
        assert!(self.host.focus(&self.focus).areas().next().is_none());
        assert!(self.input.clipboard().take_copy().is_none());
    }
}

impl Application for Browser {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: &mut self.session,
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: SIZE,
            input: &mut self.input,
        })
    }
    fn finished(&self) -> bool {
        false
    }
    fn draw(&mut self, f: &mut Frame) {
        let theme = self.session.theme();
        if f.area().height <= 2 {
            return;
        }
        let content = Rect::new(0, 1, f.area().width, f.area().height - 2);
        let panes = self
            .host
            .prepare(&self.screen, f.area().as_size(), content, &mut self.focus);
        panes.draw(f, theme, true, |frame, pane| {
            let settings = self.screen.pane(pane.id).unwrap();
            let p = pane.presentation;
            if let Some(result) = pane.draw_builtin(
                frame,
                settings,
                &mut self.session,
                Some(&mut self.utilities),
            ) {
                result.unwrap();
            } else if pane.id == BOOKMARKS {
                p.pane(settings)
                    .with_widget(&mut self.bookmarks)
                    .draw(frame, p.area, theme);
            } else {
                let inside = p.pane(settings).render(frame, p.area, theme);
                frame.render_widget(Paragraph::new("unrelated files"), inside);
            }
        });
    }
    fn event(&mut self, event: TerminalEvent) -> bool {
        let theme = self.session.theme();
        let commands = self.host.floating() == Some(COMMANDS);
        let mut input = self
            .session
            .input(&mut self.input, &mut self.host, &mut self.focus);
        let event = match event {
            TerminalEvent::Key(k) if k == key(':') => {
                let active = input.active(|_| &mut self.bookmarks).unwrap();
                self.utilities
                    .refresh(
                        active.context.pane,
                        &active.actions(&Default::default()),
                        ["Pane", "Screen", "App"],
                        theme,
                    )
                    .unwrap();
                return self
                    .host
                    .open(COMMANDS, self.screen.layout(), SIZE, &mut self.focus);
            }
            TerminalEvent::Key(k) => Event::Key(k),
            TerminalEvent::Paste(text) => Event::Paste(text),
            _ => return false,
        };
        if commands {
            let result = input
                .event(event, Instant::now(), |id| {
                    self.utilities.widget(id).unwrap()
                })
                .unwrap();
            if let InputResult::Message(message) = result {
                let intent = input
                    .complete_utility(&mut self.utilities, message, self.screen.layout(), SIZE)
                    .unwrap();
                assert!(intent.is_none());
            }
        } else {
            let result = input
                .event(event, Instant::now(), |_| &mut self.bookmarks)
                .unwrap();
            assert_eq!(result, InputResult::Handled);
        }
        true
    }
}

#[test]
fn floating_bookmarks_yank_marks_on_the_first_restored_frame() {
    let mut app = Browser::new();
    let mut terminal = Terminal::new(TestBackend::new(SIZE.width, SIZE.height)).unwrap();
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    let baseline = terminal.backend().buffer().clone();
    let cells = app.bookmarks.copy_regions().unwrap();
    assert_eq!(cells.len(), 2);
    for command in [false, true] {
        if command {
            app.queue_yank(&mut terminal);
        } else {
            assert!(terminal::dispatch(&mut app, TerminalEvent::Key(key('y'))));
        }
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("long untruncated name\t42\nhidden\t42")
        );
        let copied = terminal.backend().buffer();
        for cell in &cells {
            assert!(cell.positions().any(|p| copied[p] != baseline[p]));
        }
        for p in baseline.area.positions() {
            if !cells.iter().any(|cell| cell.contains(p)) {
                assert_eq!(copied[p], baseline[p]);
            }
        }
        assert_eq!(app.bookmarks.session.picker.rows.current(), Some(&2));
        assert_eq!(app.bookmarks.session.picker.rows.hidden_marks(), 1);
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert!(app.input.clipboard().take_copy().is_none());
    }
}

#[test]
fn floating_bookmarks_yank_waits_for_a_usable_frame() {
    let mut app = Browser::new();
    let mut terminal = Terminal::new(TestBackend::new(SIZE.width, SIZE.height)).unwrap();
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    app.queue_yank(&mut terminal);
    let mut short = Terminal::new(TestBackend::new(SIZE.width, 2)).unwrap();
    short.draw(|f| terminal::draw(&mut app, f)).unwrap();
    assert!(app.input.clipboard().take_copy().is_none());
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    assert_eq!(
        app.input.clipboard().take_copy().as_deref(),
        Some("long untruncated name\t42\nhidden\t42")
    );
    terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
    assert!(app.input.clipboard().take_copy().is_none());
}

#[test]
fn floating_bookmarks_yank_cancels_on_pane_or_screen_change() {
    for change_screen in [false, true] {
        let mut app = Browser::new();
        let mut terminal = Terminal::new(TestBackend::new(SIZE.width, SIZE.height)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        app.queue_yank(&mut terminal);
        if change_screen {
            app.screen = app.session.configuration().screen("other").unwrap().clone();
        } else {
            assert!(app.host.close(&mut app.focus));
        }
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert!(app.input.clipboard().take_copy().is_none());
        app.screen = app.session.configuration().screen("home").unwrap().clone();
        assert!(
            app.host
                .open(BOOKMARKS, app.screen.layout(), SIZE, &mut app.focus)
        );
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert!(app.input.clipboard().take_copy().is_none());
    }
}
