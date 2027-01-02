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
fn compact_chooser_keeps_omitted_targets_actionable() {
    use myr::{
        Widget,
        choice::ChoiceDialog,
        crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
        pane::PaneChooser,
        ratatui::layout::Margin,
        widget::{Event, Outcome},
    };
    use std::time::Instant;

    let config = configuration();
    let screen = config.screen("main").unwrap();
    let theme = Theme::new(false);
    let minimum = PaneChooser::spec().minimum;
    assert_eq!(minimum, Size::new(20, 6));
    for size in [minimum, Size::new(30, 12)] {
        let mut chooser = pane_chooser(screen, size, theme);
        let mut terminal = Terminal::new(TestBackend::new(size.width, size.height)).unwrap();
        let mut draw = |chooser: &mut ChoiceDialog<PaneId>, area| {
            terminal
                .draw(|frame| chooser.render(frame, area, theme))
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .chunks(size.width as usize)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
        };
        let full = Rect::new(0, 0, size.width, size.height);
        let rows = draw(&mut chooser, full);
        assert!(rows[1].starts_with('▐') && rows[1].contains("table"));
        assert!(rows[2].contains("note") && rows[2].contains("Omit"));
        assert!(rows[3].contains("summary") && rows[3].contains("In "));

        assert!(rows.last().unwrap().starts_with("└ / Filter"));
        chooser.action(Action::Down);
        let rows = draw(&mut chooser, full.inner(Margin::new(1, 1)));
        let cursor = rows.iter().find(|row| row.contains('▐')).unwrap();
        assert!(cursor.contains("note") && cursor.contains("Omi"));

        chooser.action(Action::Up);
        draw(&mut chooser, full);
        let click = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(chooser.event(click, Instant::now()), Outcome::Handled);
        let rows = draw(&mut chooser, full);
        assert!(rows[2].starts_with('▐') && rows[2].contains("note"));
        assert_eq!(chooser.action(Action::Accept), ChoiceResult::Accept(NOTE));

        chooser.action(Action::First);
        chooser.begin_filter();
        chooser.paste("note");
        let rows = draw(&mut chooser, full);
        assert!(rows[1].starts_with('▐') && rows[1].contains("note"));
        assert!(rows.last().unwrap().starts_with("└ / note "));
        assert_eq!(rows.iter().filter(|row| row.contains('/')).count(), 1);
        assert_eq!(chooser.action(Action::Accept), ChoiceResult::None);
        assert_eq!(chooser.action(Action::Accept), ChoiceResult::Accept(NOTE));
        assert_eq!(chooser.action(Action::Escape), ChoiceResult::Close);
    }
}

#[test]
fn application_modal_keeps_focus_across_layout_changes_until_closed() {
    use myr::focus::Target;

    let config = configuration();
    let layout = config.screen("main").unwrap().layout();
    let mut screen = Focus::new(layout.panes(), TABLE).unwrap();
    let mut host = PaneHost::<()>::default();
    let modal = Target::new(PaneId("app-editor"), Kind::Input);
    assert!(!host.open_floating(modal.with_focusable(false)));
    assert!(host.open_floating(modal));
    assert!(host.focus_mut(&mut screen).set_mode(Mode::Insert));
    for width in [80, 120] {
        host.arrange(
            layout,
            Size::new(width, 20),
            Rect::new(0, 0, width, 20),
            &mut screen,
        )
        .unwrap();
        assert_eq!(host.floating(), Some(modal.id));
        assert!(host.open_floating(modal));
        assert_eq!(host.focus(&screen).context().mode, Mode::Insert);
    }
    assert!(host.close(&mut screen));
    assert_eq!(host.focus(&screen).context().pane, TABLE);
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

#[test]
fn routing_cancels_widget_state_before_closing_and_preserves_messages() {
    use myr::{
        Widget,
        crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
        picker::{Item, Picker},
        table::{Column, Table, TableOptions, TableSession, TableWidget},
        widget::{Event, Outcome},
    };
    use std::time::Instant;
    let config = configuration();
    let layout = config.screen("main").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), TABLE).unwrap();
    let mut host = PaneHost::<()>::default();
    host.arrange(
        layout,
        Size::new(40, 20),
        Rect::new(0, 0, 40, 20),
        &mut focus,
    )
    .unwrap();
    assert!(host.open(TABLE, layout, Size::new(40, 20), &mut focus));
    let table = Table::new(
        vec![
            Column::text("Name", |s: &String| s.clone().into())
                .sort_by(|s| s.clone())
                .default_sort(myr::table::Direction::Ascending),
        ],
        vec![(1, "Alpha".into()), (2, "Beta".into())],
        None,
    )
    .unwrap();
    let mut widget = TableWidget::new(
        TableSession::new(
            table,
            Picker::new(vec![Item::new(1, "Alpha", ""), Item::new(2, "Beta", "")]).unwrap(),
        )
        .unwrap(),
    );
    widget.configure(&TableOptions {
        activate: true,
        multi_select: true,
        ..Default::default()
    });
    let now = Instant::now();
    for action in [Action::Filter, Action::Visual, Action::Toggle, Action::Sort] {
        assert_eq!(
            host.route_event(&mut focus, &mut widget, Event::Action(action, 1), now),
            Outcome::Handled
        );
        assert_eq!(
            host.route_event(
                &mut focus,
                &mut widget,
                Event::Action(Action::Escape, 1),
                now
            ),
            Outcome::Handled
        );
        assert_eq!(host.floating(), Some(TABLE));
    }
    assert_eq!(
        host.route_event(
            &mut focus,
            &mut widget,
            Event::Action(Action::Accept, 1),
            now
        ),
        Outcome::Message(1)
    );
    assert_eq!(
        host.route_event(
            &mut focus,
            &mut widget,
            Event::Action(Action::Custom("pause"), 1),
            now
        ),
        Outcome::Ignored
    );
    host.route_event(
        &mut focus,
        &mut widget,
        Event::Action(Action::PaneMode, 1),
        now,
    );
    assert_eq!(host.focus(&focus).context().mode, Mode::Pane);
    assert_eq!(
        host.route_event(
            &mut focus,
            &mut widget,
            Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
            now
        ),
        Outcome::Ignored
    );
    assert_eq!(widget.session.picker.rows.current(), Some(&1));
    host.route_event(
        &mut focus,
        &mut widget,
        Event::Action(Action::Escape, 1),
        now,
    );
    assert_eq!(host.floating(), Some(TABLE));
    assert_eq!(host.focus(&focus).context().mode, Mode::Normal);
    host.route_event(
        &mut focus,
        &mut widget,
        Event::Action(Action::Escape, 1),
        now,
    );
    assert_eq!(host.floating(), None);
    assert_eq!(focus.context().pane, SUMMARY);
    assert_eq!(
        host.route_event(
            &mut focus,
            &mut widget,
            Event::Action(Action::Escape, 1),
            now
        ),
        Outcome::Ignored
    );
    assert!(host.open(TABLE, layout, Size::new(40, 20), &mut focus));
    assert_eq!(widget.session.picker.rows.current(), Some(&1));
}
#[test]
fn pane_mode_directional_navigation_bypasses_widget_actions() {
    use myr::{
        ratatui::layout::Rect,
        widget::{Draw, Event, Outcome},
    };
    let config = configuration();
    let layout = config.screen("main").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), TABLE).unwrap();
    let mut host = PaneHost::<()>::default();
    host.arrange(
        layout,
        Size::new(120, 20),
        Rect::new(0, 0, 120, 20),
        &mut focus,
    )
    .unwrap();
    let mut widget = Draw(|_: &mut myr::ratatui::Frame, _: myr::widget::View| {});
    for action in [Action::PaneMode, Action::FocusRight, Action::NormalMode] {
        assert_eq!(
            host.route_event(
                &mut focus,
                &mut widget,
                Event::Action(action, 1),
                std::time::Instant::now()
            ),
            Outcome::Handled
        );
    }
    assert_eq!(focus.context().pane, NOTE);
    assert_eq!(focus.context().mode, Mode::Normal);
}

#[test]
fn passive_panes_render_but_cannot_be_focused_or_opened() {
    let catalog = PaneCatalog::new(
        [TABLE, NOTE, SUMMARY]
            .into_iter()
            .map(|id| PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind: Kind::Display,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch {
                    focusable: Some((id == TABLE).into()),
                    ..Default::default()
                },
            })
            .collect(),
    )
    .unwrap();
    let mut spec = LayoutSpec::new(GridSpec::rows(&[&["table", "summary"]]));
    spec.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 60).into(),
        GridSpec::rows(&[&["table"]]).into(),
    ));
    let config = resolve(
        &catalog,
        &[ScreenSpec::new("main", spec).with_floating(&["note"])],
        &Overrides::default(),
    )
    .unwrap();
    let screen = config.screen("main").unwrap();
    let mut focus = Focus::new(screen.layout().panes(), TABLE).unwrap();
    let mut host = PaneHost::<()>::default();
    for width in [80, 40, 80] {
        let terminal = Size::new(width, 20);
        let targets = host
            .arrange(
                screen.layout(),
                terminal,
                Rect::new(0, 0, width, 20),
                &mut focus,
            )
            .unwrap();
        assert_eq!(targets.iter().any(|p| p.id == SUMMARY), width == 80);
        if let Some(summary) = targets.iter().find(|p| p.id == SUMMARY) {
            assert_eq!(focus.target_at(summary.area.as_position()), None);
        }
        focus.cycle(false);
        focus.cycle(true);
        focus.move_to(myr::focus::Direction::Right);
        assert!(!focus.focus(SUMMARY));
        assert!(!host.open(SUMMARY, screen.layout(), terminal, &mut focus));
        assert!(!host.open(NOTE, screen.layout(), terminal, &mut focus));
        assert_eq!(focus.context().pane, TABLE);
        assert!(host.floating().is_none());
        let mut chooser = pane_chooser(screen, terminal, Theme::new(false));
        let mut output = Terminal::new(TestBackend::new(70, 12)).unwrap();
        output
            .draw(|f| chooser.render(f, f.area(), Theme::new(false)))
            .unwrap();
        let text: String = output
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("table"));
        assert!(!text.contains("summary"));
        assert!(!text.contains("note"));
    }
}

#[test]
fn passive_focus_scopes_reject_invalid_activation_and_keep_valid_fallbacks() {
    use myr::focus::Target;
    let active = Target::new(TABLE, Kind::Display);
    let passive = Target::new(SUMMARY, Kind::Display).with_focusable(false);
    let next = Target::new(NOTE, Kind::Input);
    assert!(Focus::new(vec![passive], SUMMARY).is_err());
    assert_eq!(
        Focus::new(vec![passive, active], SUMMARY)
            .unwrap()
            .context()
            .pane,
        TABLE
    );
    let mut focus = Focus::new(vec![passive, active], TABLE).unwrap();
    assert!(focus.push(vec![passive], SUMMARY, Mode::Normal).is_err());
    assert_eq!(focus.context().pane, TABLE);
    focus.replace_targets(vec![passive, next]).unwrap();
    assert_eq!(focus.context().pane, NOTE);
    focus.set_mode(Mode::Insert);
    assert!(focus.replace_targets(vec![passive]).is_err());
    assert_eq!(focus.context().pane, NOTE);
    assert_eq!(focus.context().mode, Mode::Insert);
}

#[cfg(feature = "layout-config")]
#[test]
fn focusable_settings_follow_layers_and_disable_an_open_float_on_reload() {
    let catalog = PaneCatalog::new(
        [TABLE, NOTE, SUMMARY]
            .into_iter()
            .map(|id| PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind: Kind::Display,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            })
            .collect(),
    )
    .unwrap();
    let app = parse(
        "app.myr",
        "pane summary {focusable:false} screen main {floating:['note']} [table summary]",
    )
    .unwrap()
    .application(&catalog)
    .unwrap();
    let base = app.resolve(&Overrides::default()).unwrap();
    assert!(
        !base
            .screen("main")
            .unwrap()
            .pane(SUMMARY)
            .unwrap()
            .focusable
            .value
    );
    assert!(
        base.screen("main")
            .unwrap()
            .pane(TABLE)
            .unwrap()
            .focusable
            .value
    );
    for floating in ["['note']", "[]"] {
        let enabled = parse("user.myr", "pane summary {focusable:true}").unwrap();
        let enabled = app.resolve(&enabled.overrides).unwrap();
        let screen = enabled.screen("main").unwrap();
        assert_eq!(
            screen.pane(SUMMARY).unwrap().focusable.layer,
            Layer::UserPane
        );
        let mut focus = Focus::new(screen.layout().panes(), SUMMARY).unwrap();
        let mut host = PaneHost::<()>::default();
        assert!(host.open(NOTE, screen.layout(), Size::new(80, 20), &mut focus));
        let disabled = parse("user.myr", &format!("pane summary {{focusable:true}} screen main {{floating:{floating},panes:{{summary:{{focusable:false}},note:{{focusable:false}}}}}}" )).unwrap();
        let disabled = app.resolve(&disabled.overrides).unwrap();
        let screen = disabled.screen("main").unwrap();
        assert_eq!(
            screen.pane(SUMMARY).unwrap().focusable.layer,
            Layer::UserScreen
        );
        focus.replace_targets(screen.layout().panes()).unwrap();
        host.arrange(
            screen.layout(),
            Size::new(80, 20),
            Rect::new(0, 0, 80, 20),
            &mut focus,
        )
        .unwrap();
        assert!(host.floating().is_none());
        assert_eq!(focus.context().pane, TABLE);
    }
    let invalid = parse("bad.myr", "pane summary {focusable:'no'}").unwrap_err();
    assert_eq!(invalid.message, "Expected true or false");
    assert_eq!(invalid.source.name, "bad.myr");
}
