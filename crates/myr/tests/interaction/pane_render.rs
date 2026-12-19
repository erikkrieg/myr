use myr::{
    focus::{Focus, Kind, PaneId},
    layout::*,
    pane::PaneHost,
    ratatui::{
        Terminal,
        backend::TestBackend,
        layout::{Position, Rect, Size},
        widgets::Paragraph,
    },
    theme::Theme,
};
const BODY: PaneId = PaneId("body");
const NOTE: PaneId = PaneId("note");
fn config() -> Configuration {
    let catalog = PaneCatalog::new(
        [BODY, NOTE]
            .into_iter()
            .map(|id| PaneSpec {
                name: id.0.to_string().into(),
                id,
                kind: Kind::Display,
                minimum: Size::new(10, 6),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            })
            .collect(),
    )
    .unwrap();
    let mut layout = LayoutSpec::new(GridSpec::rows(&[&["body", "note"]]));
    layout.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 100).into(),
        GridSpec::rows(&[&["body"]]).into(),
    ));
    resolve(
        &catalog,
        &[ScreenSpec::new("main", layout)],
        &Overrides::default(),
    )
    .unwrap()
}
#[test]
fn pane_render_orders_and_clears_float_and_registers_both_focus_scopes() {
    let config = config();
    let screen = config.screen("main").unwrap();
    let mut focus = Focus::new(screen.layout().panes(), BODY).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    assert!(host.open(NOTE, screen.layout(), Size::new(80, 30), &mut focus));
    let content = Rect::new(3, 2, 90, 26);
    let float = screen.pane(NOTE).unwrap().floating.area(content);
    let mut seen = Vec::new();
    terminal
        .draw(|frame| {
            frame.render_widget(Paragraph::new("header"), Rect::new(0, 0, 120, 1));
            let panes = host.prepare(screen, frame.area().as_size(), content, &mut focus);
            assert!(panes.error().is_none());
            assert_eq!(panes.fixed_targets().len(), 1);
            assert_eq!(panes.fixed_targets()[0].id, BODY);
            assert_eq!(panes.fixed_targets()[0].area, Rect::new(3, 2, 45, 26));
            panes.draw(frame, Theme::new(false), true, |frame, pane| {
                let p = pane.presentation;
                seen.push((pane.id, p.area, p.focused, p.active));
                if pane.id == BODY {
                    // Fill the future float to detect whether its undrawn cells are cleared.
                    for y in content.y..content.bottom() {
                        frame.render_widget(
                            Paragraph::new("x".repeat(content.width as usize)),
                            Rect::new(content.x, y, content.width, 1),
                        );
                    }
                } else {
                    frame.render_widget(Paragraph::new("note"), p.area);
                }
                assert_eq!(p.screen, frame.area());
            });
        })
        .unwrap();
    // Full terminal width selects two columns, even though the content is narrower.
    assert_eq!(
        seen,
        vec![
            (BODY, Rect::new(3, 2, 45, 26), false, false),
            (NOTE, float, true, true)
        ]
    );
    assert_eq!(focus.target_at(Position::new(4, 3)), Some(BODY));
    assert_eq!(
        host.focus(&focus)
            .target_at(Position::new(float.x, float.y)),
        Some(NOTE)
    );
    assert_eq!(terminal.backend().buffer()[(0, 0)].symbol(), "h");
    assert_eq!(
        terminal.backend().buffer()[(float.x, float.y + 1)].symbol(),
        " "
    );
    assert!(host.close(&mut focus));
    let panes = host.prepare(screen, Size::new(80, 30), content, &mut focus);
    terminal
        .draw(|frame| {
            panes.draw(frame, Theme::new(false), false, |_, pane| {
                assert_eq!(pane.id, BODY);
                assert_eq!(pane.presentation.area, content);
                assert!(pane.presentation.focused);
                assert!(!pane.presentation.active);
            })
        })
        .unwrap();
}
#[test]
fn anchored_float_draw_and_mouse_bounds_follow_the_visible_pane() {
    let config = config();
    let screen = config.screen("main").unwrap();
    let mut focus = Focus::new(screen.layout().panes(), BODY).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    assert!(host.open(NOTE, screen.layout(), Size::new(80, 30), &mut focus));
    let area = Rect::new(3, 2, 90, 26);
    let body = Rect::new(3, 2, 45, 26);
    for (anchor, bounds) in [(BODY, body), (PaneId("missing"), area)] {
        let expected = screen.pane(NOTE).unwrap().floating.area(bounds);
        let panes =
            host.prepare_anchored(screen, Size::new(120, 30), area, &mut focus, Some(anchor));
        let mut drawn = None;
        terminal
            .draw(|frame| {
                panes.draw(frame, Theme::new(false), true, |_, pane| {
                    if pane.id == NOTE {
                        drawn = Some(pane.presentation.area);
                    }
                })
            })
            .unwrap();
        assert_eq!(drawn, Some(expected));
        let inside = Position::new(expected.right() - 1, expected.y);
        let outside = Position::new(expected.right(), expected.y);
        assert_eq!(host.focus(&focus).target_at(inside), Some(NOTE));
        assert_eq!(host.focus(&focus).target_at(outside), None);
    }
}

#[test]
fn pane_render_keeps_float_on_small_layout_and_updates_empty_geometry() {
    let config = config();
    let screen = config.screen("main").unwrap();
    let mut host = PaneHost::<()>::default();
    let mut focus = Focus::new(screen.layout().panes(), BODY).unwrap();
    assert!(host.open(NOTE, screen.layout(), Size::new(80, 30), &mut focus));
    let mut terminal = Terminal::new(TestBackend::new(20, 10)).unwrap();
    for area in [Rect::new(3, 2, 8, 5), Rect::new(3, 2, 0, 0)] {
        let panes = host.prepare(screen, Size::new(20, 10), area, &mut focus);
        assert!(panes.error().is_some());
        assert!(panes.fixed_targets().is_empty());
        assert_eq!(focus.target_at(Position::new(3, 2)), None);
        let mut seen = Vec::new();
        terminal
            .draw(|frame| {
                panes.draw(frame, Theme::new(false), true, |_, pane| {
                    seen.push(pane.id);
                    assert_eq!(
                        pane.presentation.area,
                        screen.pane(NOTE).unwrap().floating.area(area)
                    );
                })
            })
            .unwrap();
        assert_eq!(seen, [NOTE]);
    }
    assert_eq!(host.focus(&focus).target_at(Position::new(3, 2)), None);
}

#[cfg(feature = "layout-config")]
#[test]
fn pane_render_routes_builtins_and_leaves_custom_chrome_to_app() {
    use myr::{
        help::HelpPane,
        interaction::{CommandDialog, UtilityPanes},
        pane::{PaneRender, Presentation},
        theme::{Role, THEMES},
    };
    const HELP: PaneId = PaneId("help");
    const COMMANDS: PaneId = PaneId("commands");
    let definition = ApplicationDefinition::new(
        PaneCatalog::new(vec![
            HelpPane::spec("help", HELP),
            CommandDialog::<()>::spec("commands", COMMANDS),
            PaneSpec {
                name: "body".to_string().into(),
                id: BODY,
                kind: Kind::Display,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch {
                    focusable: Some(false.into()),
                    ..Default::default()
                },
            },
        ])
        .unwrap(),
        vec![ScreenSpec::new(
            "main",
            LayoutSpec::new(GridSpec::rows(&[&["body", "help", "commands", "themes"]])),
        )],
    );
    let config = definition.resolve(&Overrides::default()).unwrap();
    let screen = config.screen("main").unwrap().clone();
    let theme = Theme::new(true);
    let mut session = ConfigSession::new(definition, config, None, true);
    let mut utilities = UtilityPanes::new(HELP, COMMANDS, BODY, theme).unwrap();
    let mut focus = Focus::new(screen.layout().panes(), HELP).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    let mut app_calls = Vec::new();
    terminal
        .draw(|frame| {
            let panes = host.prepare(&screen, frame.area().as_size(), frame.area(), &mut focus);
            let body = panes
                .fixed_targets()
                .iter()
                .find(|target| target.id == BODY)
                .unwrap();
            assert!(!body.focusable);
            assert!(!body.area.is_empty());
            panes.draw(frame, theme, true, |frame, render| {
                let settings = screen.pane(render.id).unwrap();
                if let Some(result) =
                    render.draw_builtin(frame, settings, &mut session, Some(&mut utilities))
                {
                    result.unwrap();
                    return;
                }
                app_calls.push(render.id);
                let pane = render
                    .presentation
                    .pane(settings)
                    .title_right(theme.line("loaded", Role::Muted))
                    .footer(myr::pane::Footer::new("app footer"));
                let area = pane.render(frame, render.presentation.area, theme);
                frame.render_widget(Paragraph::new("app content"), area);
            });
        })
        .unwrap();
    assert_eq!(app_calls, [BODY]);
    assert_eq!(focus.target_at(Position::new(1, 1)), None);
    let text: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("app content"));
    assert!(text.contains("app footer"));
    assert!(text.contains("loaded"));
    // Geometry-only callers can omit utilities without consuming app/utility panes.
    terminal
        .draw(|frame| {
            let render = PaneRender {
                id: HELP,
                presentation: Presentation {
                    area: frame.area(),
                    screen: frame.area(),
                    focused: true,
                    active: true,
                    theme,
                },
            };
            assert!(
                render
                    .draw_builtin(frame, screen.pane(HELP).unwrap(), &mut session, None)
                    .is_none()
            );
            let render = PaneRender {
                id: THEMES,
                ..render
            };
            assert!(
                render
                    .draw_builtin(frame, screen.pane(THEMES).unwrap(), &mut session, None)
                    .unwrap()
                    .is_ok()
            );
        })
        .unwrap();
}
