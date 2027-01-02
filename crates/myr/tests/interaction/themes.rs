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
            Role::Accent2,
            Role::Accent3,
            Role::Accent4,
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
    fn contrast_warnings_survive_loading_saving_and_watching_without_rejection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        std::fs::write(
            &path,
            "app {themes:{custom:{base:'paper',colors:{accent3:'#ded7eb'}}}}",
        )
        .unwrap();
        let app = app();
        assert_eq!(app.validate_file(&path).unwrap().document.warnings.len(), 2);
        let saved = app.save_theme(&path, "custom").unwrap();
        assert_eq!(saved.document.warnings.len(), 2);
        assert_eq!(saved.configuration.app().theme_name.value, "custom");
        let mut watcher = ConfigWatcher::spawn(&path, app, WatchOptions::default()).unwrap();
        assert_eq!(next(&mut watcher).unwrap().document.warnings.len(), 2);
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
    #[test]
    fn available_themes_include_inline_and_file_palettes_without_hiding_unavailable_files() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("dusk.json5"),
            "{base:'paper',colors:{accent:'#123456'}}",
        )
        .unwrap();
        let doc = parse(&directory.path().join("user.myr").display().to_string(),
            "app {themes:{inline:{base:'slate'}, dusk:{file:'dusk.json5'}, missing:{file:'missing.json5'}}}").unwrap();
        let config = app().resolve(&doc.overrides).unwrap();
        let choices = config.theme_choices(true);
        assert_eq!(choices.len(), BuiltinTheme::ALL.len() + 3);
        assert_eq!(
            choices
                .iter()
                .find(|c| c.name == "inline")
                .unwrap()
                .theme
                .as_ref()
                .unwrap()
                .palette(),
            BuiltinTheme::Slate.palette()
        );
        assert_eq!(
            choices
                .iter()
                .find(|c| c.name == "dusk")
                .unwrap()
                .theme
                .as_ref()
                .unwrap()
                .palette()
                .accent,
            ThemeColor::Rgb(18, 52, 86)
        );
        assert!(
            choices
                .iter()
                .find(|c| c.name == "missing")
                .unwrap()
                .theme
                .is_err()
        );
        assert_eq!(config.app().theme_name.value, "terminal");
    }
}

mod picker {
    use super::*;
    use myr::crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use myr::{
        Widget,
        theme::{ThemeChoice, ThemePicker, ThemePickerResult, ThemeSelection},
        widget::{Event, Outcome},
    };
    fn opening() -> ThemeSelection {
        ThemeSelection {
            name: "terminal".into(),
            theme: Theme::new(true),
        }
    }
    fn picker() -> ThemePicker {
        ThemePicker::new(ThemeChoice::builtins(true), opening()).unwrap()
    }
    fn key(picker: &mut ThemePicker, key: KeyCode) -> Outcome<ThemePickerResult> {
        picker.event(
            Event::Key(KeyEvent::new(key, KeyModifiers::NONE)),
            Instant::now(),
        )
    }
    fn palette_buffer(
        picker: &mut ThemePicker,
        theme: Theme,
        width: u16,
        height: u16,
    ) -> ratatui::buffer::Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|f| {
                theme.background(f, f.area());
                myr::pane::Pane::new("Themes")
                    .focused(true)
                    .with_widget(&mut *picker)
                    .draw(f, f.area(), theme);
            })
            .unwrap();
        terminal.backend().buffer().clone()
    }
    fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
        buffer.content.iter().map(|c| c.symbol()).collect()
    }
    #[test]
    fn palette_preview_labels_every_color_and_uses_raw_swatches() {
        for builtin in BuiltinTheme::ALL {
            let theme = Theme::builtin(builtin, true);
            let mut picker = ThemePicker::new(
                ThemeChoice::builtins(true),
                ThemeSelection {
                    name: builtin.name().into(),
                    theme,
                },
            )
            .unwrap();
            let buffer = palette_buffer(&mut picker, theme, 68, 24);
            let text = buffer_text(&buffer);
            assert!(text.contains("Palette"));
            assert!(
                theme
                    .palette()
                    .entries()
                    .iter()
                    .map(|(key, _)| *key)
                    .eq(myr::theme::Palette::KEYS.iter().copied())
            );
            for (key, color) in theme.palette().entries() {
                let label = format!(" {key:<11} {color}");
                let (x, y) = (0..24)
                    .find_map(|y| {
                        let line: String = (0..68).map(|x| buffer[(x, y)].symbol()).collect();
                        line.find(&label)
                            .map(|x| (line[..x].chars().count() as u16, y))
                    })
                    .unwrap_or_else(|| panic!("Missing {key} in {}", builtin.name()));
                let expected = Theme::from_palette(
                    myr::theme::Palette {
                        background: color,
                        ..theme.palette()
                    },
                    true,
                )
                .base_style()
                .bg
                .unwrap();
                assert_eq!(buffer[(x - 1, y)].symbol(), "]");
                let actual = if matches!(key, "background" | "focus") {
                    buffer[(x - 2, y)].bg
                } else {
                    buffer[(x - 2, y)].fg
                };
                assert_eq!(actual, expected, "{key}");
                assert!(!buffer[(x - 2, y)].modifier.contains(Modifier::DIM));
            }
        }
    }
    #[test]
    fn palette_group_uses_the_right_third_and_stacks_on_resize() {
        let theme = Theme::builtin(BuiltinTheme::Lavender, true);
        let mut picker = ThemePicker::new(
            ThemeChoice::builtins(true),
            ThemeSelection {
                name: "lavender".into(),
                theme,
            },
        )
        .unwrap();
        let wide = palette_buffer(&mut picker, theme, 104, 24);
        // The outer pane has two columns of padding on each side: 100 content columns.
        assert_eq!(wide[(69, 1)].symbol(), "┌");
        assert_eq!(wide[(101, 1)].symbol(), "┐");
        assert_eq!(wide[(69, 22)].symbol(), "└");
        assert_eq!(wide[(101, 22)].symbol(), "┘");
        assert_eq!(wide[(70, 3)].symbol(), " ");
        assert_eq!(wide[(71, 2)].symbol(), " ");
        assert_eq!(wide[(71, 3)].symbol(), "[");
        assert!(buffer_text(&wide).contains("codeLiteral"));
        key(&mut picker, KeyCode::Char('/'));
        picker.event(Event::Paste("slate".into()), Instant::now());
        let narrow = palette_buffer(&mut picker, theme, 68, 24);
        assert_eq!(narrow[(2, 11)].symbol(), "┌");
        assert_eq!(narrow[(65, 11)].symbol(), "┐");
        assert!(buffer_text(&narrow).contains("└ / slate "));
        assert!(!buffer_text(&narrow).contains("Filter: slate"));
        assert_eq!(picker.selected(), Some("slate"));
        let wide = palette_buffer(&mut picker, theme, 104, 24);
        assert_eq!(wide[(69, 1)].symbol(), "┌");
        assert!(buffer_text(&wide).contains("└ / slate "));
        assert!(!buffer_text(&wide).contains("Filter: slate"));
    }
    #[test]
    fn palette_preview_follows_filter_and_handles_missing_and_monochrome_choices() {
        let mut palette = BuiltinTheme::Slate.palette();
        palette.accent2 = ThemeColor::Indexed(177);
        palette.code_literal = ThemeColor::Rgb(1, 2, 3);
        let mut choices = ThemeChoice::builtins(true);
        choices.push(ThemeChoice {
            name: "custom".into(),
            description: "Custom".into(),
            theme: Ok(Theme::from_palette(palette, true)),
        });
        choices.push(ThemeChoice {
            name: "broken".into(),
            description: "Broken".into(),
            theme: Err(myr::layout::Error::new(
                &myr::layout::Source::rust("missing"),
                "Missing file",
            )),
        });
        let mut picker = ThemePicker::new(choices, opening()).unwrap();
        key(&mut picker, KeyCode::Char('/'));
        picker.event(Event::Paste("custom".into()), Instant::now());
        let buffer = palette_buffer(&mut picker, Theme::new(false), 68, 24);
        let text = buffer_text(&buffer);
        assert!(text.contains("accent2     177"));
        assert!(text.contains("codeLiteral #010203"));
        assert!(text.contains("[--]"));
        assert!(
            buffer
                .content
                .iter()
                .all(|c| !matches!(c.bg, Color::Rgb(..) | Color::Indexed(_))
                    && !matches!(c.fg, Color::Rgb(..) | Color::Indexed(_)))
        );
        key(&mut picker, KeyCode::Esc);
        key(&mut picker, KeyCode::Char('/'));
        picker.event(Event::Paste("absent".into()), Instant::now());
        assert!(
            buffer_text(&palette_buffer(&mut picker, Theme::new(true), 68, 24))
                .contains("No matching theme")
        );
        key(&mut picker, KeyCode::Esc);
        key(&mut picker, KeyCode::Char('/'));
        picker.event(Event::Paste("broken".into()), Instant::now());
        let text = buffer_text(&palette_buffer(&mut picker, Theme::new(true), 68, 24));
        assert!(text.contains("Palette unavailable"));
        assert!(!text.contains("#010203"));
    }
    #[test]
    fn small_palette_scroll_does_not_move_the_theme_cursor_or_consume_filter_text() {
        let mut picker = picker();
        let theme = opening().theme;
        palette_buffer(&mut picker, theme, 40, 16);
        for _ in 0..8 {
            key(&mut picker, KeyCode::PageDown);
        }
        assert_eq!(picker.selected(), Some("terminal"));
        assert!(buffer_text(&palette_buffer(&mut picker, theme, 40, 16)).contains("codeLiteral"));
        key(&mut picker, KeyCode::Char('/'));
        key(&mut picker, KeyCode::PageUp);
        picker.event(Event::Paste("slate".into()), Instant::now());
        assert_eq!(picker.selected(), Some("slate"));
        let buffer = palette_buffer(
            &mut picker,
            Theme::builtin(BuiltinTheme::Slate, true),
            40,
            16,
        );
        assert!(buffer_text(&buffer).contains("#e1e9f2"));
        let y = (0..16)
            .find(|&y| {
                (0..40)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    .contains("Palette")
            })
            .unwrap();
        picker.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::ScrollDown,
                column: 4,
                row: y + 1,
                modifiers: KeyModifiers::NONE,
            }),
            Instant::now(),
        );
        assert_eq!(picker.selected(), Some("slate"));
        let text = buffer_text(&palette_buffer(&mut picker, theme, 40, 16));
        assert!(!text.contains("#e1e9f2"));
        // Resize without losing the selection or panicking on an empty preview area.
        for (w, h) in [(20, 6), (1, 1), (68, 24)] {
            palette_buffer(&mut picker, theme, w, h);
        }
        assert_eq!(picker.selected(), Some("slate"));
    }
    #[test]
    fn low_contrast_is_visible_but_can_be_previewed_and_accepted() {
        let mut palette = BuiltinTheme::Paper.palette();
        palette.accent3 = palette.focus;
        let choice = ThemeChoice {
            name: "custom".into(),
            description: "Custom palette".into(),
            theme: Ok(Theme::from_palette(palette, true)),
        };
        let mut choices = ThemeChoice::builtins(true);
        choices.push(choice);
        let mut picker = ThemePicker::new(choices, opening()).unwrap();
        key(&mut picker, KeyCode::Char('/'));
        let result = picker.event(Event::Paste("custom".into()), Instant::now());
        assert!(matches!(
            result,
            Outcome::Message(ThemePickerResult::Preview(_))
        ));
        assert!(
            picker
                .warning()
                .unwrap()
                .contains("accent3 on focus (1.00:1")
        );
        assert!(picker.error().is_none());
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal
            .draw(|f| picker.render_floating(f, opening().theme))
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("Low contrast: accent3 on focus"));
        key(&mut picker, KeyCode::Enter);
        assert!(
            matches!(key(&mut picker, KeyCode::Enter), Outcome::Message(ThemePickerResult::Accept(s)) if s.name == "custom")
        );
    }
    #[test]
    fn focus_previews_keys_and_cancel_restores_the_opening_theme() {
        let mut picker = picker();
        myr::keys::Keymap::new(picker.bindings(PaneId("themes"))).unwrap();
        let Outcome::Message(ThemePickerResult::Preview(value)) =
            key(&mut picker, KeyCode::Char('j'))
        else {
            panic!("Expected preview")
        };
        assert_eq!(value.name, "lavender");
        assert_eq!(value.theme.palette(), BuiltinTheme::Lavender.palette());
        let result = picker.event(
            Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL)),
            Instant::now(),
        );
        assert_eq!(
            result,
            Outcome::Message(ThemePickerResult::Preview(opening()))
        );
        key(&mut picker, KeyCode::Down);
        assert_eq!(
            key(&mut picker, KeyCode::Esc),
            Outcome::Message(ThemePickerResult::Cancel(opening()))
        );
    }
    #[test]
    fn filtering_previews_matches_accepts_or_rolls_back_without_a_choice() {
        let mut picker = picker();
        key(&mut picker, KeyCode::Char('/'));
        let result = picker.event(Event::Paste("paper".into()), Instant::now());
        let Outcome::Message(ThemePickerResult::Preview(selection)) = result else {
            panic!("Expected filtered preview")
        };
        assert_eq!(selection.name, "paper");
        assert_eq!(key(&mut picker, KeyCode::Enter), Outcome::Handled);
        assert_eq!(
            key(&mut picker, KeyCode::Enter),
            Outcome::Message(ThemePickerResult::Accept(selection))
        );
        key(&mut picker, KeyCode::Char('/'));
        picker.event(Event::Paste("missing".into()), Instant::now());
        assert!(picker.selected().is_none());
        key(&mut picker, KeyCode::Esc);
        assert_eq!(picker.selected(), Some("paper"));
        assert_eq!(
            key(&mut picker, KeyCode::Esc),
            Outcome::Message(ThemePickerResult::Cancel(opening()))
        );
    }
    #[test]
    fn long_palette_paths_keep_the_filename_and_reason_in_view() {
        let path = format!("{}missing.json5", "directory/".repeat(40));
        let mut source = myr::layout::Source::rust(&path);
        source.line = 7;
        source.column = 5;
        let error = myr::layout::Error::new(&source, "Unknown palette entry")
            .related(&myr::layout::Source::rust("settings.myr"));
        let details = error.to_string();
        let mut choices = ThemeChoice::builtins(true);
        choices.push(ThemeChoice {
            name: "broken".into(),
            description: "Custom file".into(),
            theme: Err(error),
        });
        let mut picker = ThemePicker::new(choices, opening()).unwrap();
        assert_eq!(key(&mut picker, KeyCode::Char('G')), Outcome::Handled);
        for width in [40, 80, 140] {
            let buffer = palette_buffer(&mut picker, opening().theme, width, 24);
            let text = buffer_text(&buffer);
            assert!(text.contains("missing.json5:7:5"), "{text}");
            assert!(text.contains("Unknown palette entry"), "{text}");
            assert_eq!(picker.error(), Some(details.as_str()));
        }
        picker.set_error("Cannot save current theme");
        let buffer = palette_buffer(&mut picker, opening().theme, 80, 24);
        assert!(buffer_text(&buffer).contains("Cannot save current theme"));
    }
    #[test]
    fn clicking_a_theme_previews_it_and_unavailable_files_cannot_be_accepted() {
        let mut choices = ThemeChoice::builtins(true);
        choices.push(ThemeChoice {
            name: "broken".into(),
            description: "Custom file".into(),
            theme: Err(myr::layout::Error::new(
                &myr::layout::Source::rust("missing.json5"),
                "Cannot read theme",
            )),
        });
        let mut picker = ThemePicker::new(choices, opening()).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal
            .draw(|frame| picker.render_floating(frame, opening().theme))
            .unwrap();
        let b = terminal.backend().buffer();
        let pos = (0..24)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .find(|&(x, y)| {
                x + 5 < 100
                    && (0..5)
                        .map(|offset| b[(x + offset, y)].symbol())
                        .collect::<String>()
                        == "paper"
            })
            .unwrap();
        let result = picker.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: pos.0,
                row: pos.1,
                modifiers: KeyModifiers::NONE,
            }),
            Instant::now(),
        );
        assert!(
            matches!(result, Outcome::Message(ThemePickerResult::Preview(s)) if s.name == "paper")
        );
        assert_eq!(key(&mut picker, KeyCode::Char('G')), Outcome::Handled);
        assert!(picker.error().unwrap().contains("Cannot read theme"));
        assert_eq!(key(&mut picker, KeyCode::Enter), Outcome::Handled);
        assert_eq!(
            key(&mut picker, KeyCode::Esc),
            Outcome::Message(ThemePickerResult::Cancel(opening()))
        );
    }
}

#[test]
fn all_accents_keep_their_color_on_focused_rows_and_follow_the_active_theme() {
    for builtin in BuiltinTheme::ALL {
        let theme = Theme::builtin(builtin, true);
        let mut colors = Vec::new();
        for role in [Role::Accent, Role::Accent2, Role::Accent3, Role::Accent4] {
            let style = theme.style(role);
            assert!(style.fg.is_some());
            let mut line = theme.line("Category", role);
            theme.on_cursor(&mut line);
            assert_eq!(line.spans[0].style.fg, style.fg);
            assert_eq!(line.spans[0].style.bg, theme.cursor().bg);
            colors.push(style.fg);
        }
        for (index, color) in colors.iter().enumerate() {
            assert!(!colors[..index].contains(color));
        }
    }
}
