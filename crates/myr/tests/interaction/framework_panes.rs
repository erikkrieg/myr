use myr::{
    Widget,
    focus::{Mode, PaneId},
    help::{Help, HelpPane, HelpSettings},
    keys::{Action, Binding, Key, Keymap},
    layout::*,
    pane::Presentation,
    ratatui::{Terminal, backend::TestBackend},
    theme::Theme,
    widget::{Event, Outcome},
};
use std::time::Instant;
const HELP: PaneId = PaneId("help");
fn configuration() -> Configuration {
    resolve(
        &PaneCatalog::new(vec![HelpPane::spec("help", HELP)]).unwrap(),
        &[ScreenSpec::new(
            "main",
            LayoutSpec::new(GridSpec::rows(&[&["help"]])),
        )],
        &Overrides::default(),
    )
    .unwrap()
}
fn content(label: &'static str) -> Help {
    let bindings = vec![
        Binding::new(vec![Key::char('e')], Action::Custom("editRecord"), label),
        Binding::new(
            vec![Key::char('o')],
            Action::Custom("openRecord"),
            "Open this record",
        ),
    ];
    Help::new(&[("Application supplied actions", bindings.iter().collect())])
}
fn render(help: &mut HelpPane, settings: &PaneSettings) -> String {
    let mut terminal = Terminal::new(TestBackend::new(60, 10)).unwrap();
    terminal
        .draw(|frame| {
            help.draw(
                frame,
                settings,
                Presentation {
                    area: frame.area(),
                    screen: frame.area(),
                    focused: true,
                    active: true,
                    theme: Theme::new(false),
                },
            )
            .unwrap()
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(0, 9)].symbol(), "└");
    assert_eq!(buffer[(59, 9)].symbol(), "┘");
    buffer.content().iter().map(|c| c.symbol()).collect()
}
#[test]
fn help_pane_owns_interaction_while_the_host_replaces_its_contents() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(HELP).unwrap();
    assert_eq!(settings.title.value, "Contextual help");
    let mut help = HelpPane::new(content("Edit this record"));
    assert!(render(&mut help, settings).contains("Edit this record"));
    help.event(Event::Action(Action::Filter, 1), Instant::now());
    help.event(Event::Paste("Edit".into()), Instant::now());
    assert_eq!(help.mode(), Mode::Filter);
    help.update(content("Edit selected records"));
    assert_eq!(help.query(), "Edit");
    assert_eq!(help.filter_input().unwrap().value(), "Edit");
    let text = render(&mut help, settings);
    assert!(text.contains("Edit selected records"));
    assert!(!text.contains("Open this record"));
    assert_eq!(
        help.event(Event::Action(Action::Escape, 1), Instant::now()),
        Outcome::Handled
    );
    assert_eq!(help.query(), "");
    assert_eq!(
        help.event(Event::Action(Action::Escape, 1), Instant::now()),
        Outcome::Message(Action::Escape)
    );
    Keymap::new(help.bindings(HELP)).unwrap();
    help.configure(&HelpSettings {
        filter_enabled: false,
        ..HelpSettings::default()
    });
    assert_eq!(
        help.event(Event::Action(Action::Filter, 1), Instant::now()),
        Outcome::Ignored
    );
    assert!(help.controls(Theme::new(false)).is_none());
}
#[test]
fn help_content_updates_preserve_scroll_and_filter_cancel_restores_it() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(HELP).unwrap();
    let bindings = Keymap::standard();
    let mut help = HelpPane::new(Help::new(&[("Application", bindings.iter().collect())]));
    render(&mut help, settings);
    help.event(Event::Action(Action::Last, 1), Instant::now());
    let offset = help.offset();
    assert!(offset > 0);
    help.event(Event::Action(Action::Filter, 1), Instant::now());
    help.event(Event::Paste("missing".into()), Instant::now());
    help.update(Help::new(&[(
        "Updated application",
        bindings.iter().collect(),
    )]));
    help.event(Event::Action(Action::Escape, 1), Instant::now());
    assert_eq!(help.offset(), offset);
}
#[cfg(feature = "layout-config")]
#[test]
fn framework_help_settings_allow_presentation_overrides_but_not_content_definitions() {
    let catalog = PaneCatalog::new(vec![HelpPane::spec("help", HELP)]).unwrap();
    let app = parse(
        "app.myr",
        "pane help {title:'app help',input:'reserved'} screen main [help]",
    )
    .unwrap()
    .application(&catalog)
    .unwrap();
    let config = app
        .resolve(&parse("user.myr", "pane help {border:false,filter:{enable:false},floating:{position:'bottom',height:8}}").unwrap().overrides)
        .unwrap();
    let pane = config.screen("main").unwrap().pane(HELP).unwrap();
    assert_eq!(pane.title.value, "app help");
    assert!(!pane.border.value);
    let widget = pane.widget.get::<HelpSettings>().unwrap();
    assert!(!widget.filter_enabled);
    assert_eq!(
        widget.input.presentation,
        myr::input_area::InputPresentation::Reserved
    );
    assert_eq!(
        pane.floating
            .area(myr::ratatui::layout::Rect::new(0, 0, 80, 30)),
        myr::ratatui::layout::Rect::new(0, 22, 80, 8)
    );
    assert!(
        app.resolve(
            &parse("user.myr", "pane help {bindings:[],groups:[]}")
                .unwrap()
                .overrides
        )
        .is_err()
    );
}

#[test]
fn retained_widget_context_survives_fixed_and_floating_hosting() {
    use myr::{
        focus::{Focus, Kind, Target},
        keys::Dispatch,
        pane::PaneHost,
    };
    let main = PaneId("main");
    let mut focus = Focus::new(
        vec![Target::new(main, Kind::Rows), Target::new(HELP, Kind::List)],
        main,
    )
    .unwrap();
    let mut host = PaneHost::default();
    host.retained
        .insert(HELP, HelpPane::new(content("Edit record")));
    let mut active = None;
    assert!(host.activate(HELP, &mut active, &mut focus));
    let help = active.as_mut().unwrap();
    help.event(
        Event::from_dispatch(Dispatch::Action(Action::Filter, None)).unwrap(),
        Instant::now(),
    );
    help.event(Event::Paste("Edit".into()), Instant::now());
    assert_eq!(Widget::context(help, HELP).unwrap().mode, Mode::Filter);
    assert_eq!(Widget::context(&&mut *help, HELP).unwrap().pane, HELP);
    assert!(Event::from_dispatch(Dispatch::Pending).is_none());
    host.stash(HELP, &mut active);
    host.restore_focus(HELP, &mut focus);
    assert!(focus.is_focused(main));
    let mut floating_focus = Focus::new(vec![Target::new(main, Kind::Rows)], main).unwrap();
    assert!(host.activate(HELP, &mut active, &mut floating_focus));
    assert!(floating_focus.is_focused(main));
    assert_eq!(active.as_ref().unwrap().query(), "Edit");
    assert_eq!(
        active.as_ref().unwrap().context(HELP).unwrap().mode,
        Mode::Filter
    );
    assert!(!host.resume(HELP, &mut active));
    host.stash(HELP, &mut active);
    host.restore_focus(HELP, &mut floating_focus);
    assert!(host.activate(HELP, &mut active, &mut focus));
    assert_eq!(active.as_ref().unwrap().query(), "Edit");
    assert!(focus.is_focused(HELP));
}
