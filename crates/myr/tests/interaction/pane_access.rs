use myr::{
    actions::ActionCatalog,
    choice::ChoiceResult,
    focus::{Focus, Kind, Mode, PaneId},
    input::TextInput,
    keys::Action,
    layout::*,
    pane::{PaneHost, pane_chooser, panes_action},
    ratatui::{
        Terminal,
        backend::TestBackend,
        layout::{Rect, Size},
    },
    theme::Theme,
};
const TABLE: PaneId = PaneId("table");
const NOTE: PaneId = PaneId("note");
const SUMMARY: PaneId = PaneId("summary");
fn configuration() -> Configuration {
    let panes = PaneCatalog::new(
        [TABLE, NOTE, SUMMARY, PaneId("other-screen")]
            .into_iter()
            .map(|id| PaneSpec {
                name: id.0.to_string().into(),
                id,
                kind: if id == NOTE { Kind::Input } else { Kind::Rows },
                minimum: Size::new(4, 3),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            })
            .collect(),
    )
    .unwrap();
    let mut grid = LayoutSpec::new(GridSpec::rows(&[&["table", "note"]]));
    grid.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 60).into(),
        GridSpec::rows(&[&["summary"]]).into(),
    ));
    grid.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 100).into(),
        GridSpec::rows(&[&["table"]]).into(),
    ));
    resolve(
        &panes,
        &[ScreenSpec::new("main", grid)],
        &Overrides::default(),
    )
    .unwrap()
}
#[test]
fn pane_access_lists_screen_membership_and_uses_shared_command_and_help_metadata() {
    let config = configuration();
    let screen = config.screen("main").unwrap();
    let available = |width| {
        screen
            .layout()
            .availability(Size::new(width, 20))
            .iter()
            .map(|p| (p.target.id, p.in_grid))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        available(120),
        vec![(TABLE, true), (NOTE, true), (SUMMARY, false)]
    );
    assert_eq!(
        available(80),
        vec![(TABLE, true), (NOTE, false), (SUMMARY, false)]
    );
    assert_eq!(
        available(40),
        vec![(TABLE, false), (NOTE, false), (SUMMARY, true)]
    );
    let actions = ActionCatalog::new(vec![panes_action()]);
    assert!(actions.commands().is_ok());
    let mut chooser = pane_chooser(screen, Size::new(80, 20), Theme::new(false));
    chooser.begin_filter();
    chooser.paste("note");
    chooser.action(Action::Accept);
    assert!(matches!(
        chooser.action(Action::Accept),
        ChoiceResult::Accept(NOTE)
    ));
    let mut terminal = Terminal::new(TestBackend::new(70, 12)).unwrap();
    terminal
        .draw(|f| chooser.render(f, f.area(), Theme::new(false)))
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("Omitted · opens floating"));
    assert!(!text.contains("other-screen"));
}
#[test]
fn pane_access_preserves_draft_and_float_focus_across_resize_and_repeated_open_close() {
    let config = configuration();
    let layout = config.screen("main").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), TABLE).unwrap();
    let mut access = PaneHost::default();
    access
        .retained
        .insert(NOTE, TextInput::new("unsaved draft"));
    let mut active = None;
    for _ in 0..3 {
        access
            .arrange(
                layout,
                Size::new(80, 20),
                Rect::new(0, 0, 80, 20),
                &mut focus,
            )
            .unwrap();
        assert!(access.open(NOTE, layout, Size::new(80, 20), &mut focus));
        assert!(access.resume(NOTE, &mut active));
        assert_eq!(active.as_ref().unwrap().value(), "unsaved draft");
        assert!(access.focus_mut(&mut focus).set_mode(Mode::Insert));
        assert!(access.open(NOTE, layout, Size::new(120, 20), &mut focus));
        assert!(!access.open(PaneId("unknown"), layout, Size::new(120, 20), &mut focus));
        for width in [120, 40, 80, 120] {
            let fixed = access
                .arrange(
                    layout,
                    Size::new(width, 20),
                    Rect::new(0, 0, width, 20),
                    &mut focus,
                )
                .unwrap();
            assert!(!fixed.iter().any(|t| t.id == NOTE));
            assert_eq!(access.focus(&focus).context().pane, NOTE);
            assert_eq!(access.focus(&focus).context().mode, Mode::Insert);
        }
        access.stash(NOTE, &mut active);
        assert!(access.close(&mut focus));
        assert_eq!(focus.context().pane, TABLE);
        assert!(!access.close(&mut focus));
        let fixed = access
            .arrange(
                layout,
                Size::new(120, 20),
                Rect::new(0, 0, 120, 20),
                &mut focus,
            )
            .unwrap();
        assert!(fixed.iter().any(|t| t.id == NOTE));
        assert_eq!(focus.context().pane, TABLE);
    }
}
#[test]
fn pane_access_recovers_when_return_pane_is_omitted_and_focuses_visible_choices() {
    let config = configuration();
    let layout = config.screen("main").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), TABLE).unwrap();
    let mut access = PaneHost::<()>::default();
    access
        .arrange(
            layout,
            Size::new(80, 20),
            Rect::new(0, 0, 80, 20),
            &mut focus,
        )
        .unwrap();
    access.open(NOTE, layout, Size::new(80, 20), &mut focus);
    access
        .arrange(
            layout,
            Size::new(40, 20),
            Rect::new(0, 0, 40, 20),
            &mut focus,
        )
        .unwrap();
    access.close(&mut focus);
    assert_eq!(focus.context().pane, SUMMARY);
    access
        .arrange(
            layout,
            Size::new(120, 20),
            Rect::new(0, 0, 120, 20),
            &mut focus,
        )
        .unwrap();
    assert_eq!(focus.context().pane, TABLE);
    assert!(access.open(NOTE, layout, Size::new(120, 20), &mut focus));
    assert!(access.floating().is_none());
    assert_eq!(focus.context().pane, NOTE);
    access
        .arrange(
            layout,
            Size::new(80, 20),
            Rect::new(0, 0, 80, 20),
            &mut focus,
        )
        .unwrap();
    access
        .arrange(
            layout,
            Size::new(120, 20),
            Rect::new(0, 0, 120, 20),
            &mut focus,
        )
        .unwrap();
    assert_eq!(focus.context().pane, TABLE);
}

#[test]
fn configured_floating_panes_start_closed_and_share_the_existing_host() {
    let catalog = PaneCatalog::new(
        [TABLE, NOTE, SUMMARY]
            .into_iter()
            .map(|id| PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind: Kind::Input,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            })
            .collect(),
    )
    .unwrap();
    let config = resolve(
        &catalog,
        &[
            ScreenSpec::new("main", LayoutSpec::new(GridSpec::rows(&[&["table"]])))
                .with_floating(&["note", "summary"]),
        ],
        &Overrides::default(),
    )
    .unwrap();
    let screen = config.screen("main").unwrap();
    let layout = screen.layout();
    assert_eq!(
        layout.floating().map(|p| p.id).collect::<Vec<_>>(),
        vec![NOTE, SUMMARY]
    );
    let mut focus = Focus::new(layout.panes(), TABLE).unwrap();
    let mut host = PaneHost::<()>::default();
    let fixed = host
        .arrange(
            layout,
            Size::new(80, 20),
            Rect::new(0, 0, 80, 20),
            &mut focus,
        )
        .unwrap();
    assert_eq!(fixed.iter().map(|p| p.id).collect::<Vec<_>>(), vec![TABLE]);
    assert!(host.floating().is_none());
    assert!(host.open(NOTE, layout, Size::new(80, 20), &mut focus));
    assert_eq!(host.focus(&focus).context().pane, NOTE);
    assert!(host.open(SUMMARY, layout, Size::new(80, 20), &mut focus));
    assert_eq!(host.floating(), Some(SUMMARY));
    host.close(&mut focus);
    assert!(focus.is_focused(TABLE));
    let mut chooser = pane_chooser(screen, Size::new(80, 20), Theme::new(false));
    let mut terminal = Terminal::new(TestBackend::new(70, 12)).unwrap();
    terminal
        .draw(|f| chooser.render(f, f.area(), Theme::new(false)))
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert_eq!(text.matches("Floating").count(), 2);
}
