use super::*;
use crate::{
    Widget,
    actions::ActionDefinition,
    commands::Command,
    event::{
        Event as TerminalEvent, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind,
    },
    focus::{Kind, Mode},
    keys::{Binding, DefaultBindings, Key, Keymap, KeymapOptions},
    layout::{PaneCatalog, PaneSpec, parse},
    pane::PANE_CHOOSER,
    render::{Frame, Rect, Surface},
    terminal::{self, Application},
    widget::{Outcome, View},
};

mod configured;

const LIST: PaneId = PaneId("list");
const PREVIEW: PaneId = PaneId("preview");
const DRAFT: PaneId = PaneId("draft");
const HELP: PaneId = PaneId("help");
const COMMANDS: PaneId = PaneId("commands");
const MARK: Action = Action::Custom("mark");
const OPEN: Action = Action::Custom("open");

#[derive(Default)]
struct Probe {
    bindings: Vec<Binding>,
    presses: Vec<MouseButton>,
    marks: usize,
    owns_commands: bool,
    text: bool,
    edit: bool,
    capture: bool,
    configured: usize,
    view: Option<View>,
}

impl Widget for Probe {
    type Message = usize;
    type Settings = ();
    fn bindings(&self, _: PaneId) -> Vec<Binding> {
        self.bindings.clone()
    }
    fn render(&mut self, _: &mut Frame, view: View) {
        self.view = Some(view);
    }
    fn configure(&mut self, _: &()) {
        self.configured += 1;
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        self.capture && button == MouseButton::Left
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.text.then_some(Context {
            pane,
            kind: Kind::Display,
            mode: Mode::Insert,
        })
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        std::mem::take(&mut self.edit)
            .then(|| crate::editor::Request::new(std::process::Command::new("test-editor")))
    }
    fn editor_finished(&mut self, _: std::io::Result<std::process::ExitStatus>) -> Outcome<usize> {
        Outcome::Message(42)
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<usize> {
        match event {
            Event::Action(Action::Commands, _) if self.owns_commands => Outcome::Handled,
            Event::Mouse(mouse) => {
                if let MouseEventKind::Down(button) = mouse.kind {
                    self.presses.push(button);
                }
                Outcome::Message(self.presses.len())
            }
            Event::PointerCancelled(_) => Outcome::Message(17),
            Event::Action(MARK, count) => {
                self.marks += count;
                Outcome::Message(self.marks)
            }
            _ => Outcome::Ignored,
        }
    }
}

#[derive(Default)]
struct Widgets {
    rule: Option<(Action, Availability)>,
    retain_draft: bool,
    temporary: bool,
    list: Probe,
    preview: Probe,
    draft: Probe,
}
impl PaneWidgets for Widgets {
    type Message = (PaneId, usize);
    fn configure_when_omitted(&self, id: PaneId) -> bool {
        self.retain_draft && id == DRAFT
    }
    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Self::Message> {
        if self.temporary && id == LIST {
            return WidgetRef::view(configured::Temporary(false), move |enabled| {
                (id, usize::from(enabled))
            });
        }
        let widget = match id {
            LIST => &mut self.list,
            PREVIEW => &mut self.preview,
            DRAFT => &mut self.draft,
            _ => panic!("Unexpected app selector for {id:?}"),
        };
        let map = move |count| (id, count);
        if id == PREVIEW {
            WidgetRef::view(widget, map)
        } else {
            WidgetRef::retained(widget, map)
        }
    }
    fn decorate<'a>(&mut self, render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
        if render.id == PREVIEW {
            pane.title_right("Preview status")
                .footer(crate::pane::Footer::new("Preview footer"))
        } else {
            pane
        }
    }
    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        let rule = self.rule;
        move |context, action| match (context.pane, rule) {
            (_, Some((target, status))) if action == target => status,
            (PREVIEW, _) if action == OPEN => Availability::Hidden,
            _ => Availability::Available,
        }
    }
    fn action_label(&self, context: Context, action: Action) -> Option<Cow<'static, str>> {
        (context.pane == DRAFT && action == MARK).then_some("Mark draft".into())
    }
}

struct App {
    runtime: ConfigRuntime,
    screen: ResolvedScreen,
    host: PaneHost,
    focus: Focus,
    dispatcher: InputDispatcher,
    actions: ActionCatalog,
    utilities: UtilityPanes,
    widgets: Widgets,
}

impl App {
    fn definition() -> crate::layout::ApplicationDefinition {
        let mut specs = [LIST, PREVIEW, DRAFT]
            .map(|id| PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind: Kind::Display,
                minimum: Size::new(1, 1),
                widget: Default::default(),
                defaults: Default::default(),
            })
            .to_vec();
        specs.extend(UtilityPanes::specs(HELP, COMMANDS));
        parse(
            "test.myr",
            "screen home { floating: ['draft','help','commands'] } [list preview] cols < 60 [list]\nscreen other [list preview]",
        )
        .unwrap()
        .application(&PaneCatalog::new(specs).unwrap())
        .unwrap()
    }

    fn new() -> Self {
        let runtime = ConfigRuntime::load(Self::definition(), None, None, true).unwrap();
        let screen = runtime.configuration().screen("home").unwrap().clone();
        let mut focus = Focus::new(screen.layout().panes(), LIST).unwrap();
        let mut host = PaneHost::default();
        let frame = host.prepare(
            &screen,
            Size::new(100, 30),
            Rect::new(0, 0, 100, 30),
            &mut focus,
        );
        assert_eq!(frame.fixed_targets().len(), 2);
        let actions = ActionCatalog::new(vec![
            Command::new("mark", "Mark item", MARK)
                .aliases(&["mk"])
                .into(),
            Command::new("open", "Open path", OPEN)
                .with_arguments()
                .into(),
            ActionDefinition::new(Action::FocusPane(DRAFT), "Draft").command("draft"),
        ]);
        let keymap = Keymap::default()
            .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])
            .unwrap();
        let utilities = UtilityPanes::new(HELP, COMMANDS, LIST, runtime.session().theme()).unwrap();
        Self {
            runtime,
            screen,
            host,
            focus,
            actions,
            utilities,
            dispatcher: InputDispatcher::new(keymap),
            widgets: Widgets::default(),
        }
    }

    fn controls(&mut self) -> PaneControls<'_, &mut Widgets> {
        PaneControls {
            runtime: &mut self.runtime,
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            input: &mut self.dispatcher,
            terminal: Size::new(100, 30),
            actions: &self.actions,
            scopes: ["Content", "Home", "App"],
            utilities: &mut self.utilities,
            widgets: &mut self.widgets,
        }
    }

    fn send(&mut self, event: Event) -> PaneResult<(PaneId, usize)> {
        self.controls().event(event, Instant::now()).unwrap()
    }

    fn command(&mut self, text: &str) -> PaneResult<(PaneId, usize)> {
        assert!(self.controls().action(Action::Commands).unwrap());
        self.send(Event::Paste(text.to_owned()));
        self.send(Event::Key(KeyCode::Enter.into()))
    }
}

impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(self.controls().configuration())
    }
    fn finished(&self) -> bool {
        false
    }
    fn draw(&mut self, frame: &mut Frame) {
        let panes = self.host.prepare(
            &self.screen,
            frame.area().as_size(),
            frame.area(),
            &mut self.focus,
        );
        panes.draw(frame, self.theme(), true, |f, pane| {
            self.runtime.session_mut().draw_pane(
                f,
                pane.id,
                self.screen.pane(pane.id).unwrap(),
                pane.presentation,
            );
        });
    }
}

fn press(column: u16, button: MouseButton) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(button),
        column,
        row: 3,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn clicks_enter_the_target_once_and_never_fall_through_a_float() {
    let mut app = App::new();
    app.focus.set_mode(Mode::Pane);
    assert_eq!(
        app.send(press(73, MouseButton::Right)),
        PaneResult::Message((PREVIEW, 1))
    );
    assert_eq!(app.controls().context().mode, Mode::Normal);
    assert_eq!(
        app.send(press(3, MouseButton::Middle)),
        PaneResult::Message((LIST, 1))
    );
    assert!(app.controls().open(DRAFT).unwrap());
    assert_eq!(app.send(press(73, MouseButton::Left)), PaneResult::Ignored);
    assert_eq!(app.widgets.list.presses, [MouseButton::Middle]);
    assert_eq!(app.widgets.preview.presses, [MouseButton::Right]);
    assert!(app.widgets.draft.presses.is_empty());
}

#[test]
fn widget_command_mode_wins_and_unclaimed_quit_reaches_the_app() {
    let mut app = App::new();
    app.widgets.list.owns_commands = true;
    assert_eq!(
        app.send(Event::Key(KeyCode::Char(':').into())),
        PaneResult::Handled
    );
    assert_eq!(app.controls().active(), LIST);
    assert_eq!(
        app.send(Event::Key(KeyCode::Char('q').into())),
        PaneResult::Action(Action::QUIT, 1)
    );
}

#[test]
fn stale_hit_area_cannot_open_an_omitted_pane_but_an_explicit_action_can() {
    let mut app = App::new();
    let mut controls = app.controls();
    controls.terminal = Size::new(50, 30);
    let now = Instant::now();
    assert_eq!(
        controls.event(press(71, MouseButton::Left), now).unwrap(),
        PaneResult::Handled
    );
    assert_eq!(controls.active(), LIST);
    assert!(controls.widgets.preview.presses.is_empty());
    assert_eq!(
        controls
            .event(Event::Action(Action::FocusPane(PREVIEW), 1), now)
            .unwrap(),
        PaneResult::Handled
    );
    assert_eq!(controls.host.floating(), Some(PREVIEW));
    assert_eq!(
        controls
            .event(Event::Key(KeyCode::Char(':').into()), now)
            .unwrap(),
        PaneResult::Handled
    );
    assert_eq!(controls.active(), COMMANDS);
    controls.event(Event::Paste("mark".into()), now).unwrap();
    assert_eq!(
        controls
            .event(Event::Key(KeyCode::Enter.into()), now)
            .unwrap(),
        PaneResult::Message((PREVIEW, 1))
    );
    assert_eq!(controls.host.floating(), Some(PREVIEW));
}

#[test]
fn a_registration_alone_cannot_offer_or_run_a_pane_action() {
    let mut app = App::new();
    app.screen = app.runtime.configuration().screen("other").unwrap().clone();
    assert!(app.screen.pane(DRAFT).is_some());
    assert!(!app.controls().available(DRAFT));
    app.widgets.rule = Some((MARK, Availability::RequiresPane(DRAFT)));
    app.widgets
        .list
        .bindings
        .push(Binding::new(vec![Key::char('m')], MARK, "Mark"));
    let actions = app.controls().refresh().unwrap();
    for action in [
        MARK,
        Action::FocusPane(DRAFT),
        Action::Help,
        Action::Commands,
    ] {
        assert!(!actions.entries.iter().any(|entry| entry.action == action));
        assert_eq!(app.send(Event::Action(action, 1)), PaneResult::Handled);
    }
    assert_eq!(
        app.send(Event::Key(KeyCode::Char('m').into())),
        PaneResult::Handled
    );
    assert_eq!(app.widgets.list.marks, 0);
    assert_eq!(app.controls().active(), LIST);

    app.screen = app.runtime.configuration().screen("home").unwrap().clone();
    app.focus.set_available(DRAFT, false);
    assert_eq!(app.send(Event::Action(MARK, 1)), PaneResult::Handled);
    app.focus.set_available(DRAFT, true);
    assert_eq!(
        app.send(Event::Action(MARK, 1)),
        PaneResult::Message((LIST, 1))
    );
}

#[test]
fn screen_checks_apply_to_inactive_screens_and_all_grid_sizes() {
    let mut app = App::definition();
    app.panes = app.panes.check_screens(|screen| match screen.name() {
        "home" => screen.require_focus([DRAFT]),
        _ => screen.allow_only(&[LIST, PREVIEW]),
    });
    let resolve = |text| app.resolve(&parse("user.myr", text).unwrap().overrides);
    for (text, name) in [
        ("screen home { floating: ['help'] }", "home"),
        ("pane draft { focusable: false }", "home"),
        ("screen other [list] cols < 80 [list draft]", "other"),
        ("screen other { floating: ['draft'] }", "other"),
    ] {
        let error = resolve(text).unwrap_err();
        assert_eq!(error.source.name, "user.myr");
        assert!(error.message.contains(name) && error.message.contains("draft"));
    }
    let config = resolve("screen home { floating: [] } [list] cols < 80 [list draft]").unwrap();
    let home = config.screen("home").unwrap();
    assert!(home.layout().is_focusable(DRAFT));
    assert_eq!(
        home.screen_settings().filter(|(id, _)| *id == LIST).count(),
        1
    );
    assert!(config.screen("other").unwrap().pane(DRAFT).is_some());
}

#[test]
fn unavailable_targets_are_skipped_by_clicks_shortcuts_navigation_and_discovery() {
    let mut app = App::new();
    app.focus.set_available(PREVIEW, false);
    app.focus.set_available(DRAFT, false);
    assert_eq!(app.send(press(64, MouseButton::Left)), PaneResult::Ignored);
    assert!(!app.controls().action(Action::FocusPane(PREVIEW)).unwrap());
    assert!(!app.controls().open(DRAFT).unwrap());
    assert!(!app.host.open(
        DRAFT,
        app.screen.layout(),
        Size::new(100, 30),
        &mut app.focus
    ));
    let right = KeyEvent::new(KeyCode::Char('L'), KeyModifiers::SHIFT);
    app.send(Event::Key(right));
    assert!(app.focus.is_focused(LIST));
    app.send(Event::Action(Action::FocusNext, 1));
    assert!(app.focus.is_focused(LIST));
    assert!(app.widgets.list.presses.is_empty() && app.widgets.preview.presses.is_empty());
    assert!(
        !app.controls()
            .refresh()
            .unwrap()
            .entries
            .iter()
            .any(|item| item.action == Action::FocusPane(DRAFT))
    );
    app.focus
        .replace_targets(app.screen.layout().panes())
        .unwrap();
    assert!(!app.controls().open(DRAFT).unwrap());
    app.focus.set_available(PREVIEW, true);
    app.host
        .arrange(
            app.screen.layout(),
            Size::new(100, 30),
            Rect::new(0, 0, 100, 30),
            &mut app.focus,
        )
        .unwrap();
    app.send(Event::Key(right));
    assert!(app.focus.is_focused(PREVIEW));
    app.focus.set_available(PREVIEW, false);
    assert!(app.focus.is_focused(LIST));
    app.focus.set_available(DRAFT, true);
    assert!(app.controls().action(Action::FocusPane(DRAFT)).unwrap());
    assert_eq!(app.host.floating(), Some(DRAFT));
}

#[test]
fn configured_chooser_uses_live_availability_and_returns_to_the_original_pane() {
    let mut app = App::new();
    assert!(app.controls().open(PREVIEW).unwrap());
    app.focus.set_available(DRAFT, false);
    assert!(app.controls().action(Action::Custom("panes")).unwrap());
    let mut surface = Surface::new(100, 30);
    surface.draw(|f| terminal::draw(&mut app, f));
    assert_eq!(app.controls().active(), PANE_CHOOSER);
    assert!(surface.text().contains("preview"));
    assert!(!surface.text().contains("draft"));
    app.focus.set_available(DRAFT, true);
    surface.draw(|f| terminal::draw(&mut app, f));
    assert!(surface.text().contains("draft"));
    terminal::dispatch(&mut app, TerminalEvent::Key(KeyCode::Esc.into()));
    assert_eq!(app.controls().active(), PREVIEW);
}

#[test]
fn commands_restore_the_origin_before_dispatch_and_keep_arguments_and_counts() {
    let mut app = App::new();
    assert!(app.controls().open(DRAFT).unwrap());
    assert_eq!(
        app.send(Event::Key(KeyCode::Char('?').into())),
        PaneResult::Handled
    );
    assert_eq!(app.controls().active(), HELP);
    assert_eq!(app.command("mark"), PaneResult::Message((DRAFT, 1)));
    assert_eq!(app.host.floating(), Some(DRAFT));
    assert_eq!(
        app.send(Event::Action(MARK, 4)),
        PaneResult::Message((DRAFT, 5))
    );
    assert_eq!(
        app.send(Event::Action(OPEN, 7)),
        PaneResult::Action(OPEN, 7)
    );
    assert_eq!(
        app.command("open folder with spaces"),
        PaneResult::Invocation(OPEN, "folder with spaces".into())
    );
    assert_eq!(app.controls().active(), DRAFT);
    assert_eq!(app.widgets.list.marks, 0);
}

#[test]
fn availability_is_checked_after_key_resolution_and_before_widget_or_host_input() {
    let mut app = App::new();
    let keys = vec![Key::char('z'), Key::char('m')];
    app.widgets
        .list
        .bindings
        .push(Binding::new(keys.clone(), MARK, "Mark"));
    app.dispatcher.set_keymap(
        Keymap::with_options(
            vec![Binding::new(keys, OPEN, "Shadowed host action")],
            KeymapOptions {
                counted_motions: true,
            },
        )
        .unwrap(),
    );
    let send = |app: &mut App, key| app.send(Event::Key(KeyCode::Char(key).into()));
    assert_eq!(send(&mut app, '2'), PaneResult::Handled);
    assert_eq!(send(&mut app, 'z'), PaneResult::Handled);
    app.widgets.rule = Some((MARK, Availability::Unavailable));
    assert_eq!(send(&mut app, 'm'), PaneResult::Handled);
    assert_eq!(app.send(Event::Action(MARK, 3)), PaneResult::Handled);
    assert_eq!(app.widgets.list.marks, 0);

    app.widgets.rule = Some((MARK, Availability::Hidden));
    let actions = app.controls().refresh().unwrap();
    assert!(actions.hint_key(MARK).is_none());
    assert!(
        !actions
            .commands()
            .unwrap()
            .entries()
            .iter()
            .any(|e| e.action == MARK)
    );
    assert_eq!(send(&mut app, '4'), PaneResult::Handled);
    assert_eq!(send(&mut app, 'z'), PaneResult::Handled);
    assert_eq!(send(&mut app, 'm'), PaneResult::Message((LIST, 4)));
    assert_eq!(app.widgets.list.marks, 4);
}

#[test]
fn commands_recheck_the_restored_pane_before_invoking_actions_or_arguments() {
    let mut app = App::new();
    assert!(app.controls().open(DRAFT).unwrap());
    for (name, action) in [
        ("mk", MARK),
        ("open some file", OPEN),
        ("theme", Action::Custom("theme")),
    ] {
        app.widgets.rule = None;
        assert!(app.controls().open(COMMANDS).unwrap());
        app.send(Event::Paste(name.into()));
        app.widgets.rule = Some((action, Availability::Unavailable));
        assert_eq!(
            app.send(Event::Key(KeyCode::Enter.into())),
            PaneResult::Handled
        );
        assert_eq!(app.controls().active(), DRAFT);
        assert_eq!(app.widgets.draft.marks, 0);
        assert!(!app.runtime.session().active());
    }
    app.widgets.rule = None;
    let commands = app.controls().refresh().unwrap().commands().unwrap();
    let mark = commands
        .entries()
        .iter()
        .find(|c| c.action == MARK)
        .unwrap();
    assert_eq!(mark.description, "Mark draft");
    assert_eq!(mark.aliases, ["mk"]);
    assert_eq!(app.command("mk"), PaneResult::Message((DRAFT, 1)));
}

#[test]
fn cancelled_or_newly_blocked_origins_never_invoke_a_command() {
    let mut app = App::new();
    app.controls().open(DRAFT).unwrap();
    app.controls().open(COMMANDS).unwrap();
    app.send(Event::Paste("mark".into()));
    assert_eq!(
        app.send(Event::Key(KeyCode::Esc.into())),
        PaneResult::Handled
    );
    assert_eq!(app.controls().active(), DRAFT);
    app.controls().open(COMMANDS).unwrap();
    app.send(Event::Paste("mark".into()));
    app.focus.set_available(DRAFT, false);
    assert_eq!(
        app.send(Event::Key(KeyCode::Enter.into())),
        PaneResult::Handled
    );
    assert_eq!(app.controls().active(), LIST);
    assert_eq!((app.widgets.list.marks, app.widgets.draft.marks), (0, 0));
}

#[test]
fn framework_commands_and_app_edit_commands_remain_distinct() {
    let mut app = App::new();
    assert!(
        !app.controls()
            .action(Action::Custom("editDocument"))
            .unwrap()
    );
    assert!(
        app.controls()
            .action(Action::Custom("editPaneConfig"))
            .is_err()
    );
    assert_eq!(app.command("navigationKeys hl"), PaneResult::Handled);
    let update = app.runtime.session_mut().take_update().unwrap();
    assert_eq!(
        update.app().navigation_keys.value,
        crate::focus::NavigationKeys::Hl
    );
    app.controls().open(PREVIEW).unwrap();
    assert!(
        !app.controls()
            .refresh()
            .unwrap()
            .entries
            .iter()
            .any(|item| item.action == OPEN)
    );
}
