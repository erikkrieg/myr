use myr::{
    focus::{Focus, Kind, PaneId},
    input::TextInput,
    layout::*,
    pane::{PaneHost, pane_chooser_in},
    ratatui::{
        Terminal,
        backend::TestBackend,
        layout::{Rect, Size},
    },
    theme::Theme,
};
const A: PaneId = PaneId("a");
const B: PaneId = PaneId("b");
const C: PaneId = PaneId("c");
const FLOAT: PaneId = PaneId("float");
fn catalog() -> PaneCatalog {
    PaneCatalog::new(
        [A, B, C, FLOAT]
            .map(|id| PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind: Kind::Input,
                minimum: Size::new(4, 3),
                widget: Default::default(),
                defaults: Default::default(),
            })
            .to_vec(),
    )
    .unwrap()
}
fn definition() -> ApplicationDefinition {
    let mut child = LayoutSpec::new(GridSpec::rows(&[&["b"]]));
    child.variants = vec![
        (
            Condition::Compare(Dimension::Rows, Comparison::Less, 10).into(),
            GridSpec::rows(&[&["a"]]).into(),
        ),
        (
            Condition::Compare(Dimension::Cols, Comparison::Less, 60).into(),
            GridSpec::rows(&[&["a", "b"]]).into(),
        ),
    ];
    let mut layout = LayoutSpec::new(
        GridSpec::rows(&[&["work", "c"]])
            .with_columns(&[Track::Flex(1), Track::Fixed(20)])
            .with_gaps(1, 0)
            .with_group(GroupSpec::new("work", child)),
    );
    layout.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 80).into(),
        GridSpec::rows(&[&["c"]]).into(),
    ));
    let mut screen = ScreenSpec::new("home", layout);
    screen.settings.floating = Some(vec!["float".to_owned().into()].into());
    ApplicationDefinition::new(catalog(), vec![screen])
}
fn ids(targets: &[myr::focus::Target]) -> Vec<PaneId> {
    targets.iter().map(|t| t.id).collect()
}
#[test]
fn nested_variants_use_allocated_size_first_match_and_root_uses_terminal() {
    let config = definition().resolve(&Overrides::default()).unwrap();
    let layout = config.screen("home").unwrap().layout();
    let wide = Size::new(140, 50);
    let compact = layout.select(wide).targets(Rect::new(3, 2, 70, 8)).unwrap();
    assert_eq!(ids(&compact), [A, C]);
    assert_eq!(compact[0].area, Rect::new(3, 2, 49, 8));
    let tall = layout
        .select(wide)
        .targets(Rect::new(3, 2, 70, 14))
        .unwrap();
    assert_eq!(ids(&tall), [A, B, C]);
    assert_eq!(tall[0].area, Rect::new(3, 2, 24, 14));
    assert_eq!(tall[1].area, Rect::new(27, 2, 25, 14));
    assert_eq!(
        ids(&layout
            .select(Size::new(70, 50))
            .targets(Rect::new(0, 0, 120, 20))
            .unwrap()),
        [C]
    );
    assert_eq!(ids(&layout.panes()), [B, A, C, FLOAT]);
}
#[test]
fn child_errors_clear_all_focus_areas_and_keep_source_path_and_dimensions() {
    let mut panes = catalog();
    let mut specs: Vec<_> = panes.iter().cloned().collect();
    specs.iter_mut().find(|p| p.id == A).unwrap().minimum = Size::new(1, 1);
    panes = PaneCatalog::new(specs).unwrap();
    let mut child = GroupSpec::new("inside", LayoutSpec::new(GridSpec::rows(&[&["b"]])));
    child.name.source = Source::rust("inside definition");
    let tree = LayoutSpec::new(GridSpec::rows(&[&["a", "work"]]).with_group(GroupSpec::new(
        "work",
        LayoutSpec::new(GridSpec::rows(&[&["inside"]]).with_group(child)),
    )));
    let config = resolve(
        &panes,
        &[ScreenSpec::new("home", tree)],
        &Overrides::default(),
    )
    .unwrap();
    let layout = config.screen("home").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), B).unwrap();
    layout
        .arrange(Size::new(40, 10), Rect::new(0, 0, 40, 10), &mut focus)
        .unwrap();
    let error = layout
        .arrange(Size::new(40, 10), Rect::new(0, 0, 40, 2), &mut focus)
        .unwrap_err();
    match error {
        ArrangeError::Group {
            path,
            source,
            area,
            cause,
        } => {
            assert_eq!(path, ["work", "inside"]);
            assert_eq!(source.name, "inside definition");
            assert_eq!(area, Rect::new(20, 0, 20, 2));
            assert_eq!(
                *cause,
                ArrangeError::Pane(TooSmall {
                    pane: B,
                    minimum: Size::new(4, 3),
                    available: Size::new(20, 2)
                })
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(focus.target_at((1, 1).into()), None);
    assert_eq!(focus.target_at((21, 1).into()), None);
    assert!(focus.is_focused(B));
    layout
        .arrange(Size::new(40, 10), Rect::new(0, 0, 40, 10), &mut focus)
        .unwrap();
    assert!(focus.is_focused(B));
}
#[test]
fn layout_focus_preserves_visible_identity_and_explicit_host_order() {
    let config = definition().resolve(&Overrides::default()).unwrap();
    let layout = config.screen("home").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), A).unwrap();
    layout
        .arrange(Size::new(140, 50), Rect::new(0, 0, 70, 14), &mut focus)
        .unwrap();
    assert!(focus.is_focused(A));
    layout
        .arrange(Size::new(140, 50), Rect::new(0, 0, 140, 14), &mut focus)
        .unwrap();
    assert!(focus.is_focused(B));
    let mut reverse = layout.panes();
    reverse.reverse();
    let mut focus = Focus::new(reverse, A).unwrap();
    layout
        .arrange(Size::new(140, 50), Rect::new(0, 0, 140, 14), &mut focus)
        .unwrap();
    assert!(focus.is_focused(C));
}
#[test]
fn hidden_child_and_configured_float_share_retained_host_without_duplicate_rendering() {
    let config = definition().resolve(&Overrides::default()).unwrap();
    let screen = config.screen("home").unwrap();
    let layout = screen.layout();
    let terminal = Size::new(140, 50);
    let area = Rect::new(3, 2, 70, 8);
    assert!(
        !layout
            .availability_in(terminal, area)
            .iter()
            .find(|p| p.target.id == B)
            .unwrap()
            .in_grid
    );
    assert!(
        layout
            .availability(terminal)
            .iter()
            .find(|p| p.target.id == B)
            .unwrap()
            .in_grid
    );
    let mut focus = Focus::new(layout.panes(), A).unwrap();
    let mut host = PaneHost::default();
    host.retained.insert(B, TextInput::new("retained draft"));
    let mut active = None;
    host.arrange(layout, terminal, area, &mut focus).unwrap();
    assert!(host.open_in(B, layout, terminal, area, &mut focus));
    assert!(host.resume(B, &mut active));
    assert_eq!(host.floating(), Some(B));
    let visible = host
        .arrange(layout, terminal, Rect::new(3, 2, 70, 14), &mut focus)
        .unwrap();
    assert_eq!(ids(&visible), [A, C]);
    assert_eq!(active.as_ref().unwrap().value(), "retained draft");
    host.stash(B, &mut active);
    assert!(host.close(&mut focus));
    let visible = host
        .arrange(layout, terminal, Rect::new(3, 2, 70, 14), &mut focus)
        .unwrap();
    assert_eq!(ids(&visible), [A, B, C]);
    assert!(host.open_in(B, layout, terminal, Rect::new(3, 2, 70, 14), &mut focus));
    assert_eq!(host.floating(), None);
    assert!(host.resume(B, &mut active));
    assert_eq!(active.as_ref().unwrap().value(), "retained draft");
    assert!(host.open_in(FLOAT, layout, terminal, area, &mut focus));
    assert_eq!(host.floating(), Some(FLOAT));
    let mut chooser = pane_chooser_in(screen, terminal, area, Theme::new(false));
    let mut display = Terminal::new(TestBackend::new(70, 16)).unwrap();
    display
        .draw(|f| chooser.render(f, f.area(), Theme::new(false)))
        .unwrap();
    let text: String = display
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("Omitted · opens floating"));
    assert!(!text.contains("work"));
}
#[test]
fn settings_only_overrides_inherit_groups_and_layout_override_replaces_them() {
    let mut app = definition();
    app.screens[0].settings.panes.insert(
        "a".into(),
        PanePatch {
            title: Some("app screen".to_owned().into()),
            ..Default::default()
        },
    );
    let mut user = Overrides::default();
    user.panes.insert(
        "a".into(),
        PanePatch {
            title: Some("user pane".to_owned().into()),
            ..Default::default()
        }
        .into(),
    );
    user.screens.push(ScreenOverride {
        name: "home".to_owned().into(),
        settings: ScreenPatch::default(),
        layout: None,
    });
    let resolved = app.resolve(&user).unwrap();
    assert_eq!(
        resolved
            .screen("home")
            .unwrap()
            .pane(A)
            .unwrap()
            .title
            .value,
        "user pane"
    );
    assert_eq!(
        ids(&resolved.screen("home").unwrap().layout().panes()),
        [B, A, C, FLOAT]
    );
    user.screens[0].settings.panes.insert(
        "a".into(),
        PanePatch {
            title: Some("user screen".to_owned().into()),
            ..Default::default()
        },
    );
    user.screens[0].layout = Some(LayoutSpec::new(GridSpec::rows(&[&["a"]])));
    let resolved = app.resolve(&user).unwrap();
    assert_eq!(
        resolved
            .screen("home")
            .unwrap()
            .pane(A)
            .unwrap()
            .title
            .value,
        "user screen"
    );
    assert_eq!(
        ids(&resolved.screen("home").unwrap().layout().panes()),
        [A, FLOAT]
    );
}
#[cfg(feature = "layout-config")]
#[test]
fn nested_source_edits_preserve_inheritance_and_pane_settings() {
    let app = definition();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    std::fs::write(&path, "// keep\nscreen home {title:'Mine'}\n").unwrap();
    for scope in [EditScope::File, EditScope::Screen("home".into())] {
        let mut buffer = app.prepare_buffer(&path, scope, None).unwrap();
        let text = std::fs::read_to_string(buffer.path()).unwrap();
        assert!(text.contains("group \"work\""));
        assert!(!buffer.sync(&app).unwrap());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "// keep\nscreen home {title:'Mine'}\n"
        );
    }
    let mut buffer = app
        .prepare_buffer(
            &path,
            EditScope::ScreenPane {
                screen: "home".into(),
                pane: "b".into(),
            },
            None,
        )
        .unwrap();
    std::fs::write(buffer.path(), "screen home {panes:{b:{title:'edited'}}}").unwrap();
    assert!(buffer.sync(&app).unwrap());
    let config = app.validate_file(&path).unwrap().configuration;
    assert_eq!(
        config.screen("home").unwrap().pane(B).unwrap().title.value,
        "edited"
    );
    assert_eq!(
        ids(&config.screen("home").unwrap().layout().panes()),
        [B, A, C, FLOAT]
    );
    std::fs::write(&path, "screen home [a]").unwrap();
    let buffer = app
        .prepare_buffer(&path, EditScope::Screen("home".into()), None)
        .unwrap();
    let text = std::fs::read_to_string(buffer.path()).unwrap();
    assert!(!text.contains("work"));
    assert!(text.contains("a"));
}

#[cfg(feature = "layout-config")]
#[test]
fn nested_buffer_changes_only_pin_edited_geometry_and_reject_invalid_or_conflicting_saves() {
    let app = definition();
    for scope in [EditScope::File, EditScope::Screen("home".into())] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let original = "// outside\npane c {title:'unchanged'}\nscreen home {title:'Mine'}\n";
        std::fs::write(&path, original).unwrap();
        let mut buffer = app.prepare_buffer(&path, scope, None).unwrap();
        let baseline = std::fs::read_to_string(buffer.path()).unwrap();
        let settings = baseline.replace("\"Mine\"", "\"Renamed\"");
        assert_ne!(baseline, settings);
        std::fs::write(buffer.path(), &settings).unwrap();
        assert!(buffer.sync(&app).unwrap());
        let user = std::fs::read_to_string(&path).unwrap();
        assert!(!user.contains("group"));
        assert!(user.starts_with("// outside\npane c {title:'unchanged'}"));
        let geometry = settings.replace("\"work\" \"c\"", "\"c\" \"work\"");
        assert_ne!(settings, geometry);
        std::fs::write(buffer.path(), &geometry).unwrap();
        assert!(buffer.sync(&app).unwrap());
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("group \"work\""));
        let config = app.validate_file(&path).unwrap().configuration;
        let targets = config
            .screen("home")
            .unwrap()
            .layout()
            .select(Size::new(140, 50))
            .targets(Rect::new(0, 0, 140, 20))
            .unwrap();
        assert_eq!(ids(&targets), [C, A, B]);
        assert!(saved.starts_with("// outside\npane c {title:'unchanged'}"));
        std::fs::write(
            buffer.path(),
            geometry.replace("group \"work\"", "group \"missing\""),
        )
        .unwrap();
        assert!(buffer.sync(&app).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        std::fs::write(buffer.path(), &settings).unwrap();
        assert!(buffer.sync(&app).unwrap());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("group"));
        std::fs::write(&path, "// concurrent edit\nscreen home {title:'External'}").unwrap();
        std::fs::write(buffer.path(), geometry).unwrap();
        assert!(buffer.sync(&app).is_err());
        assert!(std::fs::read_to_string(&path).unwrap().contains("External"));
    }
}
