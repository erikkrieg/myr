use super::*;
use myr::theme::{BuiltinTheme, ThemeColor};

#[test]
fn theme_backgrounds_cover_panes_footers_and_cursor_semantics() {
    use myr::{
        pane::{Footer, Pane},
        ratatui::widgets::{Clear, Paragraph},
    };
    for builtin in BuiltinTheme::ALL {
        let theme = Theme::builtin(builtin, true);
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        terminal
            .draw(|frame| {
                theme.background(frame, frame.area());
                frame.render_widget(Clear, Rect::new(2, 1, 36, 8));
                let body = Pane::new("theme")
                    .focused(true)
                    .footer(Footer::new("footer"))
                    .render(frame, Rect::new(2, 1, 36, 8), theme);
                let mut line = ratatui::text::Line::from(vec![
                    theme.span("gain", Role::Positive),
                    theme.span(" detail", Role::Muted),
                ]);
                theme.on_cursor(&mut line);
                frame.render_widget(Paragraph::new(line), Rect { height: 1, ..body });
            })
            .unwrap();
        let b = terminal.backend().buffer();
        let bg = theme.base_style().bg.unwrap();
        assert_eq!(b[(0, 0)].bg, bg);
        assert_eq!(b[(4, 7)].bg, bg);
        assert_eq!(b[(4, 7)].fg, theme.base_style().fg.unwrap());
        assert_eq!(b[(4, 2)].bg, theme.cursor().bg.unwrap());
        assert_eq!(b[(4, 2)].fg, theme.style(Role::Positive).fg.unwrap());
        assert!(b[(4, 2)].modifier.contains(Modifier::BOLD));
        assert!(!b[(9, 2)].modifier.contains(Modifier::BOLD));
    }
}

#[test]
fn loading_titles_and_key_hints_keep_the_active_background() {
    use myr::{
        loading::{LoadStatus, LoadingIndicator},
        pane::Pane,
    };
    let now = Instant::now();
    for builtin in BuiltinTheme::ALL {
        let theme = Theme::builtin(builtin, true);
        for status in [
            LoadStatus::Loading(LoadingIndicator::new(now)),
            LoadStatus::Failed,
        ] {
            let mut terminal = Terminal::new(TestBackend::new(50, 10)).unwrap();
            terminal
                .draw(|frame| {
                    theme.background(frame, frame.area());
                    Pane::new("data")
                        .focused(true)
                        .title_right(status.line(now, theme))
                        .render(frame, frame.area(), theme);
                })
                .unwrap();
            let b = terminal.backend().buffer();
            for x in 0..50 {
                assert_eq!(b[(x, 0)].bg, theme.base_style().bg.unwrap());
            }
            if matches!(status, LoadStatus::Loading(_)) {
                let line: String = (0..50).map(|x| b[(x, 0)].symbol()).collect();
                let x = line.chars().position(|c| c == 'L').unwrap() as u16;
                assert_eq!(b[(x, 0)].fg, theme.base_style().fg.unwrap());
                assert!(!b[(x, 0)].modifier.contains(Modifier::DIM));
            }
            let binding = myr::keys::Binding::new(
                vec![myr::keys::Key::char('q')],
                Action::Custom("quit"),
                "Quit",
            );
            terminal
                .draw(|frame| {
                    theme.background(frame, frame.area());
                    myr::pane::key_hints(frame, &[&binding], theme);
                })
                .unwrap();
            assert!(
                terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .all(|cell| cell.bg == theme.base_style().bg.unwrap())
            );
        }
    }
}

#[test]
fn monochrome_ignores_custom_colors_and_json5_roles_use_the_palette() {
    let plain = Theme::new(false);
    for builtin in BuiltinTheme::ALL {
        let theme = Theme::builtin(builtin, false);
        for role in [
            Role::Text,
            Role::Strong,
            Role::Muted,
            Role::Keybind,
            Role::Accent,
            Role::Positive,
            Role::Negative,
            Role::Warning,
            Role::Chart,
            Role::Busy,
        ] {
            assert_eq!(theme.style(role), plain.style(role));
        }
        assert_eq!(theme.cursor(), plain.cursor());
        assert_eq!(theme.base_style(), plain.base_style());
    }
    let mut palette = BuiltinTheme::Slate.palette();
    palette.accent = ThemeColor::Indexed(177);
    let theme = Theme::from_palette(palette, true);
    assert_eq!(theme.style(Role::Accent).fg, Some(Color::Indexed(177)));
    #[cfg(feature = "json5")]
    {
        palette.code_key = ThemeColor::Rgb(1, 2, 3);
        assert_eq!(
            Theme::from_palette(palette, true).style(Role::CodeKey).fg,
            Some(Color::Rgb(1, 2, 3))
        );
    }
}

#[cfg(feature = "layout-config")]
mod config {
    use super::*;
    use myr::layout::*;
    fn app() -> ApplicationDefinition {
        ApplicationDefinition::new(
            PaneCatalog::new(vec![PaneSpec {
                name: "main".to_owned().into(),
                id: PaneId("main"),
                kind: Kind::Display,
                minimum: myr::ratatui::layout::Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            }])
            .unwrap(),
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["main"]])),
            )],
        )
        .with_app_settings(SettingsContract::default())
    }
    fn next(watcher: &mut ConfigWatcher) -> Result<Reload, Error> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(update) = watcher.take_update() {
                return update;
            }
            assert!(Instant::now() < deadline, "No configuration update");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn theme_file_changes_reload_and_recover_without_touching_user_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let palette = dir.path().join("dusk.json5");
        std::fs::write(
            &path,
            "app {theme:'dusk', themes:{dusk:{file:'dusk.json5'}}}",
        )
        .unwrap();
        std::fs::write(&palette, "{base:'lavender'}").unwrap();
        let mut watcher = ConfigWatcher::spawn(
            &path,
            app(),
            WatchOptions {
                poll_interval: Some(Duration::from_millis(10)),
                debounce: Duration::from_millis(20),
                allow_initial_missing: false,
            },
        )
        .unwrap();
        let original = next(&mut watcher).unwrap().configuration;
        assert_eq!(original.app().theme.value, BuiltinTheme::Lavender.palette());
        std::fs::write(&palette, "{base:'paper'}").unwrap();
        assert_eq!(
            next(&mut watcher).unwrap().configuration.app().theme.value,
            BuiltinTheme::Paper.palette()
        );
        std::fs::write(&palette, "{colors:{accent:'broken'}}").unwrap();
        assert!(
            next(&mut watcher)
                .unwrap_err()
                .source
                .name
                .ends_with("dusk.json5")
        );
        std::fs::remove_file(&palette).unwrap();
        assert!(next(&mut watcher).is_err());
        std::fs::write(&palette, "{base:'slate'}").unwrap();
        assert_eq!(
            next(&mut watcher).unwrap().configuration.app().theme.value,
            BuiltinTheme::Slate.palette()
        );
        assert_eq!(original.app().theme.value, BuiltinTheme::Lavender.palette());
        std::fs::write(&path, "app {theme:'paper'}").unwrap();
        assert_eq!(
            next(&mut watcher).unwrap().configuration.app().theme.value,
            BuiltinTheme::Paper.palette()
        );
    }
    #[test]
    fn scoped_edits_validate_theme_files_relative_to_destination_and_keep_references() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        std::fs::write(dir.path().join("dusk.json5"), "{base:'slate'}").unwrap();
        std::fs::write(
            &path,
            "app {theme:'dusk', themes:{dusk:{file:'dusk.json5'}}}",
        )
        .unwrap();
        let application = app();
        let mut buffer = application
            .prepare_buffer(&path, EditScope::Application, None)
            .unwrap();
        let text = std::fs::read_to_string(buffer.path()).unwrap();
        std::fs::write(buffer.path(), text.replace("\"dusk\",", "\"paper\",")).unwrap();
        assert!(buffer.sync(&application).unwrap());
        let text = std::fs::read_to_string(buffer.path()).unwrap();
        std::fs::write(buffer.path(), text.replace("\"paper\",", "\"dusk\",")).unwrap();
        assert!(buffer.sync(&application).unwrap());
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("file:'dusk.json5'"));
        assert_eq!(
            application
                .resolve(
                    &parse(&path.display().to_string(), &saved)
                        .unwrap()
                        .overrides
                )
                .unwrap()
                .app()
                .theme
                .value,
            BuiltinTheme::Slate.palette()
        );
    }
}
