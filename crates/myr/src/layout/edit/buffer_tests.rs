use super::*;

fn application() -> ApplicationDefinition {
    super::super::tests::application()
}
fn screen_pane() -> EditScope {
    EditScope::ScreenPane {
        screen: "Overview".into(),
        pane: "table".into(),
    }
}
fn write(buffer: &EditBuffer, text: &str) {
    fs::write(buffer.path(), text).unwrap();
}
#[test]
fn buffers_show_defaults_without_creating_or_pinning_user_settings() {
    let app = application();
    for scope in [
        EditScope::File,
        EditScope::Pane("table".into()),
        EditScope::Screen("Overview".into()),
        screen_pane(),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let mut buffer = app.prepare_buffer(&path, scope, Some("Overview")).unwrap();
        let text = fs::read_to_string(buffer.path()).unwrap();
        assert!(text.contains("App default"));
        assert!(text.contains("\n  \""));
        assert!(!text.contains("// \""));
        let parsed = parse("buffer", &text).unwrap();
        assert!(!parsed.overrides.panes.is_empty() || !parsed.overrides.screens.is_empty());
        write(&buffer, &text.replace(": ", ":  "));
        assert!(!buffer.sync(&app).unwrap());
        assert_ne!(buffer.path(), path);
        assert!(!path.exists());
        assert!(!buffer.sync(&app).unwrap());
        assert!(!path.exists());
    }
}
#[test]
fn editing_a_pane_tint_does_not_pin_the_inherited_overlay() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let source = "app {floatingOverlay:'#24184880'}\n";
    fs::write(&path, source).unwrap();
    let mut draft = app
        .prepare_buffer(&path, screen_pane(), Some("Overview"))
        .unwrap();
    let before = fs::read_to_string(draft.path()).unwrap();
    assert!(before.contains("\"overlay\": \"#24184880\""));
    assert!(!draft.sync(&app).unwrap());
    write(&draft, &before.replace("#24184880", "#012345"));
    assert!(draft.sync(&app).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with(source));
    assert!(saved.contains("#012345"));
    assert!(!saved.contains("height"));
    assert!(!saved.contains("width"));
    write(&draft, "screen Overview {panes:{table:{}}}");
    assert!(draft.sync(&app).unwrap());
    let config = app.validate_file(&path).unwrap().configuration;
    let table = config
        .screen("Overview")
        .unwrap()
        .pane(crate::focus::PaneId("table"))
        .unwrap();
    assert_eq!(table.floating.overlay.layer, Layer::User);
}

#[test]
fn pane_saves_preserve_other_declarations_and_deleting_restores_inheritance() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let other = "\r\n// sibling comment\r\nscreen Overview {title:'Mine'} [table notes] cols < 80 [table]\r\n";
    fs::write(&path, format!("pane table {{title:'Old'}}{other}")).unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Pane("table".into()), Some("Overview"))
        .unwrap();
    write(
        &buffer,
        "pane table {title:'New', /* retained */ border:false}",
    );
    assert!(buffer.sync(&app).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.ends_with(other));
    assert!(saved.contains("New"));
    assert!(
        !app.validate_file(&path)
            .unwrap()
            .configuration
            .screen("Overview")
            .unwrap()
            .pane(crate::focus::PaneId("table"))
            .unwrap()
            .border
            .value
    );
    write(&buffer, "// remove override");
    buffer.sync(&app).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), other);
}
#[test]
fn screen_pane_saves_touch_only_the_selected_value_and_preserve_layout_variants() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let original = "// keep\nscreen Overview {title:'Mine', panes:{notes:{title:'Keep'}, table:{title:'Old'}}} [table notes] cols < 80 [table]\npane notes {border:false}\n";
    fs::write(&path, original).unwrap();
    let mut buffer = app.prepare_buffer(&path, screen_pane(), None).unwrap();
    write(&buffer, "screen Overview {panes:{table:{title:'New'}}}");
    buffer.sync(&app).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("title:'Old'", "title:\"New\"")
    );
    write(&buffer, "");
    buffer.sync(&app).unwrap();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        original.replace("table:{title:'Old'}", "")
    );
}
#[test]
fn active_screen_layout_is_not_pinned_until_edited() {
    let mut app = application();
    app.screens[0].layout.variants.push((
        Condition::And(
            Box::new(Condition::Compare(Dimension::Cols, Comparison::Less, 80)),
            Box::new(Condition::Compare(Dimension::Rows, Comparison::Greater, 5)),
        )
        .into(),
        GridSpec::rows(&[&["table"]]).into(),
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Screen("Overview".into()), None)
        .unwrap();
    let generated = fs::read_to_string(buffer.path()).unwrap();
    assert!(generated.contains("cols < 80"));
    let renamed = generated.replace("\"title\": \"Overview\"", "\"title\": \"Renamed\"");
    write(&buffer, &renamed);
    buffer.sync(&app).unwrap();
    assert!(
        app.validate_file(&path).unwrap().document.overrides.screens[0]
            .layout
            .is_none()
    );
    write(&buffer, &renamed.replace("cols < 80", "cols < 90"));
    buffer.sync(&app).unwrap();
    let loaded = app.validate_file(&path).unwrap();
    assert_eq!(
        loaded.document.overrides.screens[0]
            .layout
            .as_ref()
            .unwrap()
            .variants
            .len(),
        1
    );
    assert!(
        loaded.document.overrides.screens[0]
            .settings
            .panes
            .is_empty()
    );
    write(&buffer, &renamed);
    buffer.sync(&app).unwrap();
    assert!(
        app.validate_file(&path).unwrap().document.overrides.screens[0]
            .layout
            .is_none()
    );
}
#[test]
fn invalid_out_of_scope_and_conflicting_saves_preserve_file_and_draft() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(&path, "// original\n").unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Pane("table".into()), None)
        .unwrap();
    for invalid in [
        "pane table {border:'wrong'}",
        "pane table {",
        "pane notes {border:false}",
        "screen Overview {title:'No'}",
    ] {
        write(&buffer, invalid);
        assert!(buffer.sync(&app).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "// original\n");
        assert_eq!(fs::read_to_string(buffer.path()).unwrap(), invalid);
    }
    write(&buffer, "pane table {border:false}");
    fs::write(&path, "// concurrent save\n").unwrap();
    assert!(buffer.sync(&app).unwrap_err().message.contains("changed"));
    assert_eq!(fs::read_to_string(path).unwrap(), "// concurrent save\n");
    assert!(buffer.has_unsynced_changes());
}
#[test]
fn global_buffer_syncs_only_explicit_values_and_can_repair_invalid_files() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let generated = fs::read_to_string(buffer.path()).unwrap();
    write(
        &buffer,
        &generated.replacen("\"title\": \"App default\",", "\"title\": \"Changed\",", 1),
    );
    buffer.sync(&app).unwrap();
    let loaded = app.validate_file(&path).unwrap();
    assert_eq!(loaded.document.overrides.panes.len(), 1);
    assert_eq!(
        loaded.document.overrides.panes["table"]
            .value
            .title
            .as_ref()
            .unwrap()
            .value,
        "Changed"
    );
    assert!(loaded.document.overrides.screens.is_empty());
    fs::write(&path, "pane table {").unwrap();
    assert!(app.prepare_buffer(&path, screen_pane(), None).is_err());
    let mut repair = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    write(&repair, "pane table {title:'Repaired'}");
    repair.sync(&app).unwrap();
    app.validate_file(path).unwrap();
}
#[cfg(unix)]
#[test]
fn buffer_sync_preserves_symlinks_permissions_and_unicode_context() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let link = dir.path().join("link.myr");
    fs::write(&path, "// preserve\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&path, &link).unwrap();
    let mut buffer = app
        .prepare_buffer(
            &link,
            EditScope::ScreenPane {
                screen: "Écran".into(),
                pane: "café".into(),
            },
            None,
        )
        .unwrap();
    write(&buffer, "screen 'Écran' {panes:{'café':{title:'Café'}}}");
    buffer.sync(&app).unwrap();
    assert!(fs::symlink_metadata(link).unwrap().file_type().is_symlink());
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .starts_with("// preserve\n")
    );
}

#[test]
fn nested_widget_settings_keep_json5_values_and_user_comments() {
    let mut app = application();
    let catalog = app
        .panes
        .iter()
        .cloned()
        .map(|mut pane| {
            if pane.name.value == "table" {
                pane.widget = WidgetSettings::new(
                    Options::object([(
                        "custom",
                        Options::object([
                            ("enabled", true.into()),
                            ("limit", Options::new(Value::Number("0x10".into()))),
                        ]),
                    )]),
                    |_| Ok(()),
                );
            }
            pane
        })
        .collect();
    app.panes = PaneCatalog::new(catalog).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(
        &path,
        "pane table {custom:{enabled:false /* preserve */}}\nscreen Overview [table notes]\n",
    )
    .unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Pane("table".into()), None)
        .unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    assert!(text.contains("\"limit\": 0x10,"));
    write(
        &buffer,
        &text.replace("\"limit\": 0x10,", "\"limit\": 0x20,"),
    );
    buffer.sync(&app).unwrap();
    let saved = fs::read_to_string(path).unwrap();
    assert!(saved.contains("/* preserve */"));
    assert!(saved.ends_with("screen Overview [table notes]\n"));
    assert!(saved.contains("0x20"));
}
#[test]
fn invalid_save_diagnostics_are_available_in_the_reopened_buffer() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    write(&buffer, "pane table {border:'wrong'}");
    let error = buffer.sync(&app).unwrap_err();
    buffer.annotate_error(&error).unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    assert!(text.starts_with("// config-error:"));
    assert!(text.contains("border:'wrong'"));
    assert!(!path.exists());
    write(&buffer, &text.replace("border:'wrong'", "border:false"));
    buffer.sync(&app).unwrap();
    assert!(!fs::read_to_string(path).unwrap().contains("config-error:"));
}

#[test]
fn diagnostic_cleanup_preserves_comment_like_text_inside_json5_strings_and_comments() {
    let text = "pane table {title:'first\\\n// context: literal // inherited from user\\\nlast'}\n/*\n// context: comment // inherited from user\n*/\n// \"border\": true, // inherited from framework\n";
    let cleaned = super::reference::clean(text);
    assert!(cleaned.contains("// context: literal // inherited from user"));
    assert!(cleaned.contains("// context: comment // inherited from user"));
    assert_eq!(cleaned, text);
    assert_eq!(
        parse("before", text).unwrap().overrides.panes["table"]
            .value
            .title
            .as_ref()
            .unwrap()
            .value,
        parse("after", &cleaned).unwrap().overrides.panes["table"]
            .value
            .title
            .as_ref()
            .unwrap()
            .value
    );
}

#[test]
fn reopening_diagnostics_preserve_the_entire_body_including_multiline_strings() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let body = "pane table {title:'first\\\n// config-error: literal\\\nlast', border:'wrong'}";
    write(&buffer, body);
    let error = buffer.sync(&app).unwrap_err();
    buffer.annotate_error(&error).unwrap();
    buffer.annotate_error(&error).unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    assert_eq!(text.split_once('\n').unwrap().1, body);
}

#[test]
fn live_sync_waits_for_stable_saves_before_replacing_valid_configuration() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(&path, "pane table {title:'Before'}").unwrap();
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let start = Instant::now();
    write(&buffer, "");
    assert!(buffer.poll_at(&app, start).is_none());
    write(&buffer, "pane table {");
    assert!(
        buffer
            .poll_at(&app, start + Duration::from_millis(300))
            .is_none()
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "pane table {title:'Before'}"
    );
    write(&buffer, "pane table {title:'After'}");
    assert!(
        buffer
            .poll_at(&app, start + Duration::from_millis(600))
            .is_none()
    );
    assert!(
        buffer
            .poll_at(&app, start + Duration::from_millis(900))
            .unwrap()
            .unwrap()
    );
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "pane table {title:\"After\"}"
    );
}

#[test]
fn draft_read_error_restarts_the_stable_save_check() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let before = "pane table {title:'Before'}";
    let after = "pane table {title:'After'}";
    fs::write(&path, before).unwrap();
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let start = Instant::now();
    let interval = Duration::from_millis(250);

    write(&buffer, after);
    assert!(buffer.poll_at(&app, start).is_none());
    fs::write(buffer.path(), [0xff]).unwrap();
    assert!(matches!(
        buffer.poll_at(&app, start + interval),
        Some(Err(_))
    ));

    write(&buffer, after);
    assert!(buffer.poll_at(&app, start + interval * 2).is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    assert!(buffer.poll_at(&app, start + interval * 3).unwrap().unwrap());
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "pane table {title:\"After\"}"
    );
    assert!(buffer.poll_at(&app, start + interval * 4).is_none());
}

#[test]
fn global_edits_preserve_existing_empty_blocks_and_their_comments() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(
        &path,
        "pane notes { /* intentional placeholder */ }\npane table {title:'Before'}\n",
    )
    .unwrap();
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let text = fs::read_to_string(buffer.path())
        .unwrap()
        .replace("\"title\": \"Before\"", "\"title\": \"After\"");
    write(&buffer, &text);
    buffer.sync(&app).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("/* intentional placeholder */"));
    let loaded = app.validate_file(&path).unwrap();
    assert!(loaded.document.overrides.panes.contains_key("notes"));
    assert_eq!(
        loaded.document.overrides.panes["table"]
            .value
            .title
            .as_ref()
            .unwrap()
            .value,
        "After"
    );
    fs::write(
        &path,
        "pane notes { /* keep during repair */ }\npane table {",
    )
    .unwrap();
    let mut repair = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    write(
        &repair,
        "pane notes { /* keep during repair */ }\npane table {title:'Repaired'}",
    );
    repair.sync(&app).unwrap();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("/* keep during repair */")
    );
}

#[test]
fn effective_values_include_all_layers_and_changed_defaults_are_not_pinned_elsewhere() {
    let mut app = application();
    app.screens[0].settings.panes.insert(
        "table".into(),
        PanePatch {
            title: Some("Screen default".to_owned().into()),
            ..Default::default()
        },
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(
        &path,
        "pane table {title:'Everywhere'}\nscreen Overview {panes:{table:{title:'Here'}}}",
    )
    .unwrap();
    let mut buffer = app.prepare_buffer(&path, screen_pane(), None).unwrap();
    let original = fs::read_to_string(buffer.path()).unwrap();
    assert!(original.contains("\"title\": \"Here\""));
    write(&buffer, &original.replace("\"Here\"", "\"Everywhere\""));
    buffer.sync(&app).unwrap();
    assert!(
        !app.validate_file(&path).unwrap().document.overrides.screens[0]
            .settings
            .panes
            .contains_key("table")
    );
    // A global pane edit must not freeze unchanged effective values into each screen.
    let mut global = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let before = fs::read_to_string(global.path()).unwrap();
    write(
        &global,
        &before.replacen("\"Everywhere\"", "\"New default\"", 1),
    );
    global.sync(&app).unwrap();
    let loaded = app.validate_file(&path).unwrap();
    assert!(
        loaded.document.overrides.screens[0]
            .settings
            .panes
            .is_empty()
    );
    assert_eq!(
        loaded
            .configuration
            .screen("Overview")
            .unwrap()
            .pane(crate::focus::PaneId("table"))
            .unwrap()
            .title
            .value,
        "New default"
    );
}

#[test]
fn deleting_a_field_and_repeated_saves_preserve_untouched_explicit_overrides() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let original = "pane table {title:'Pinned', /* keep */ border:true}\n";
    fs::write(&path, original).unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Pane("table".into()), None)
        .unwrap();
    let before = fs::read_to_string(buffer.path()).unwrap();
    write(&buffer, &before.replace("\"Pinned\"", "\"Changed\""));
    buffer.sync(&app).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("'Pinned'", "\"Changed\"")
    );
    write(&buffer, &before.replace("  \"title\": \"Pinned\",\n", ""));
    buffer.sync(&app).unwrap();
    let loaded = app.validate_file(&path).unwrap();
    assert!(
        loaded.document.overrides.panes["table"]
            .value
            .title
            .is_none()
    );
    assert!(
        loaded.document.overrides.panes["table"]
            .value
            .border
            .is_some()
    );
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("/* keep */ border:true")
    );
    // Returning to an inherited value removes the override written by this edit session.
    write(&buffer, &before.replace("\"Pinned\"", "\"App default\""));
    buffer.sync(&app).unwrap();
    assert!(
        app.validate_file(&path).unwrap().document.overrides.panes["table"]
            .value
            .title
            .is_none()
    );
}

#[test]
fn resetting_inherited_border_preserves_explicit_peers_and_responsive_layout_on_reopen() {
    use crate::focus::PaneId;
    use ratatui::layout::Size;

    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    for (table, remaining) in [
        ("table:{border:false},", ""),
        (
            "table:{border:false,/* pinned */ focusable:true},",
            "table:{/* pinned */ focusable:true},",
        ),
    ] {
        let source = |table: &str| {
            format!(
                "screen Overview {{title:'Mine',panes:{{{table}/* peer */ notes:{{title:'Note',border:true}}}}}} [table notes] cols < 80 [table]\r\n"
            )
        };
        fs::write(&path, source(table)).unwrap();
        let mut buffer = app.prepare_buffer(&path, screen_pane(), None).unwrap();
        let draft = fs::read_to_string(buffer.path()).unwrap();
        assert!(!draft.contains("notes"));
        write(
            &buffer,
            &draft.replace("\"border\": false", "\"border\": true"),
        );
        assert!(buffer.sync(&app).unwrap());
        drop(buffer);
        assert_eq!(fs::read_to_string(&path).unwrap(), source(remaining));

        let loaded = app.validate_file(&path).unwrap();
        let screen = loaded.configuration.screen("Overview").unwrap();
        assert_eq!(screen.title().value, "Mine");
        assert!(screen.pane(PaneId("table")).unwrap().border.value);
        assert_eq!(screen.pane(PaneId("notes")).unwrap().title.value, "Note");
        for (width, count) in [(79, 1), (80, 2)] {
            let grid = screen.layout().select(Size::new(width, 24));
            assert_eq!(grid.panes().count(), count);
        }
        let mut reopened = app.prepare_buffer(&path, screen_pane(), None).unwrap();
        let text = fs::read_to_string(reopened.path()).unwrap();
        assert!(text.contains("\"border\": true"));
        assert!(!reopened.sync(&app).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), source(remaining));
    }
}

#[test]
fn screen_only_pane_edit_preserves_unselected_overrides_when_cleared() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(&path, "screen Overview {title:'Mine',panes:{table:{border:false},notes:{title:'Note'}}} [table notes]").unwrap();
    let mut buffer = app.prepare_buffer(&path, screen_pane(), None).unwrap();
    write(&buffer, "screen Overview {}");
    buffer.sync(&app).unwrap();
    let loaded = app.validate_file(path).unwrap();
    let screen = &loaded.document.overrides.screens[0];
    assert_eq!(screen.settings.title.as_ref().unwrap().value, "Mine");
    assert_eq!(
        screen.settings.panes["notes"].title.as_ref().unwrap().value,
        "Note"
    );
    assert!(!screen.settings.panes.contains_key("table"));
    assert!(screen.layout.is_some());
}

#[test]
fn user_defined_screens_show_active_layouts_and_save_only_changed_settings() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let original = "screen Custom {title:'Custom title'} [table] cols < 80 [notes]";
    fs::write(&path, original).unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Screen("Custom".into()), None)
        .unwrap();
    let before = fs::read_to_string(buffer.path()).unwrap();
    assert!(before.contains("\"notes\"") && before.contains("\"App default\""));
    write(&buffer, &before.replace("\"Custom title\"", "\"Updated\""));
    buffer.sync(&app).unwrap();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        original.replace("'Custom title'", "\"Updated\"")
    );
}

#[test]
fn screen_pane_edit_can_add_settings_to_a_layout_only_declaration() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let layout = "[table notes] cols < 80 [table] // keep";
    fs::write(&path, format!("screen Overview {layout}")).unwrap();
    let mut buffer = app.prepare_buffer(&path, screen_pane(), None).unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    write(&buffer, &text.replace("\"App default\"", "\"Changed\""));
    buffer.sync(&app).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.ends_with(layout));
    let loaded = app.validate_file(path).unwrap();
    let patch = &loaded.document.overrides.screens[0].settings.panes["table"];
    assert_eq!(patch.title.as_ref().unwrap().value, "Changed");
    assert!(patch.border.is_none());
}

#[test]
fn active_screen_values_respect_application_customization_policy() {
    let mut app = application();
    app.screens[0].customizable = false;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    fs::write(&path, "pane table {title:'User default'}").unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Screen("Overview".into()), None)
        .unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    assert!(text.contains("\"App default\""));
    assert!(!text.contains("User default"));
    write(
        &buffer,
        &text.replace("\"App default\"", "\"Attempted change\""),
    );
    assert!(buffer.sync(&app).is_err());
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "pane table {title:'User default'}"
    );
}

#[test]
fn generated_scoped_saves_preserve_siblings_and_unchanged_inheritance() {
    let app = application();
    for seed in 0..32 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let sibling = format!(
            "\n// untouched 猫 {seed}\npane notes {{title:'Sibling {seed}',border:false}}\nscreen Overview [table notes]\n"
        );
        let original = format!("pane table {{title:'Old {seed}'}}{sibling}");
        fs::write(&path, &original).unwrap();
        let mut draft = app
            .prepare_buffer(&path, EditScope::Pane("table".into()), None)
            .unwrap();
        let active = fs::read_to_string(draft.path()).unwrap();
        write(&draft, &myr_language::format("draft.myr", &active).unwrap());
        assert!(!draft.sync(&app).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        write(&draft, "pane table {border:");
        assert!(draft.sync(&app).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        write(
            &draft,
            &active.replace(&format!("Old {seed}"), &format!("Changed {seed}")),
        );
        assert!(draft.sync(&app).unwrap());
        let saved = fs::read_to_string(&path).unwrap();
        assert_eq!(
            saved,
            format!("pane table {{title:\"Changed {seed}\"}}{sibling}")
        );
        write(&draft, "");
        assert!(draft.sync(&app).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), sibling);
    }
}

#[test]
fn spans_survive_scoped_edits_and_only_deliberate_grid_changes_are_pinned() {
    let mut app = application();
    app.screens[0].layout = LayoutSpec::new(GridSpec::rows(&[&["table", "table", "notes"]]));
    app.screens[0].layout.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 80).into(),
        GridSpec::rows(&[&["table"]]).into(),
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Screen("Overview".into()), None)
        .unwrap();
    let generated = fs::read_to_string(buffer.path()).unwrap();
    assert!(generated.contains("\"table\" \"table\" \"notes\""));
    assert!(!buffer.sync(&app).unwrap());
    assert!(!path.exists());
    let renamed = generated.replace("\"title\": \"Overview\"", "\"title\": \"Renamed\"");
    write(&buffer, &renamed);
    assert!(buffer.sync(&app).unwrap());
    assert!(
        app.validate_file(&path).unwrap().document.overrides.screens[0]
            .layout
            .is_none()
    );
    write(
        &buffer,
        &renamed.replace(
            "\"table\" \"table\" \"notes\"",
            "\"table\" \"notes\" \"notes\"",
        ),
    );
    assert!(buffer.sync(&app).unwrap());
    let loaded = app.validate_file(&path).unwrap();
    let spec = loaded.document.overrides.screens[0]
        .layout
        .as_ref()
        .unwrap();
    assert_eq!(spec.variants.len(), 1);
    assert_eq!(spec.default.value.cells[0][1].value, "notes");
    let saved = fs::read_to_string(&path).unwrap();
    write(
        &buffer,
        &renamed.replace(
            "\"table\" \"table\" \"notes\"",
            "{rowGap:1} \"table\" \"notes\"",
        ),
    );
    assert!(buffer.sync(&app).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    write(&buffer, &renamed);
    assert!(buffer.sync(&app).unwrap());
    assert!(
        app.validate_file(&path).unwrap().document.overrides.screens[0]
            .layout
            .is_none()
    );
}

#[test]
fn application_buffer_edits_only_changed_leaves_and_restores_inheritance() {
    let mut app = application();
    app.settings = SettingsContract::open(Options::object([
        ("startScreen", "Overview".into()),
        (
            "custom",
            Options::object([("banner", "App".into()), ("enabled", true.into())]),
        ),
    ]));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let sibling = "// preserve me\npane table {title:'My table'}\n";
    fs::write(&path, sibling).unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Application, None)
        .unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    assert!(text.contains("\n    \"banner\": \"App\","));
    assert!(parse("buffer", &text).unwrap().overrides.screens.is_empty());
    assert!(!buffer.sync(&app).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), sibling);
    write(&buffer, &text.replace("\"App\"", "\"Mine\""));
    assert!(buffer.sync(&app).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with(sibling));
    assert!(!saved.contains("startScreen"));
    assert!(!saved.contains("enabled"));
    assert_eq!(
        app.validate_file(&path)
            .unwrap()
            .configuration
            .app()
            .custom
            .values
            .path(&["custom", "banner"])
            .unwrap()
            .string()
            .unwrap()
            .value,
        "Mine"
    );
    write(
        &buffer,
        "app {custom:{enabled:true}, startScreen:'Overview'}",
    );
    assert!(buffer.sync(&app).unwrap());
    assert_eq!(
        app.validate_file(&path)
            .unwrap()
            .configuration
            .app()
            .custom
            .values
            .path(&["custom", "banner"])
            .unwrap()
            .string()
            .unwrap()
            .value,
        "App"
    );
    let saved = fs::read_to_string(&path).unwrap();
    for invalid in [
        "app {startScreen:'missing'}",
        "app {} pane table {title:'Outside'}",
    ] {
        write(&buffer, invalid);
        assert!(buffer.sync(&app).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    }
}

#[test]
fn file_buffer_includes_app_and_pane_buffers_cannot_change_it() {
    let mut app = application();
    app.settings = SettingsContract::open(Options::object([("banner", "App".into())]));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app.prepare_buffer(&path, EditScope::File, None).unwrap();
    let text = fs::read_to_string(buffer.path()).unwrap();
    assert!(text.contains("app {"));
    write(
        &buffer,
        &text.replace("\"banner\": \"App\"", "\"banner\": \"Changed\""),
    );
    assert!(buffer.sync(&app).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("screen"));
    assert!(!saved.contains("pane"));
    let mut pane = app
        .prepare_buffer(&path, EditScope::Pane("table".into()), None)
        .unwrap();
    write(&pane, "app {banner:'Outside'}");
    assert!(pane.sync(&app).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    write(&buffer, "");
    assert!(buffer.sync(&app).unwrap());
    assert!(
        parse("user.myr", &fs::read_to_string(&path).unwrap())
            .unwrap()
            .overrides
            .app
            .is_none()
    );
}

#[test]
fn application_draft_survives_editor_restart() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let recovery = dir.path().join("recovery");
    let buffer = app
        .prepare_recoverable_buffer(&path, EditScope::Application, None, &recovery)
        .unwrap();
    let draft_path = buffer.path();
    write(&buffer, "app {startScreen:");
    drop(buffer);
    let mut reopened = app
        .prepare_recoverable_buffer(&path, EditScope::Application, None, &recovery)
        .unwrap();
    assert_eq!(reopened.path(), draft_path);
    assert!(reopened.sync(&app).is_err());
    assert!(!path.exists());
    write(&reopened, "app {startScreen:'Overview'}");
    assert!(reopened.sync(&app).unwrap());
    assert_eq!(
        app.validate_file(&path)
            .unwrap()
            .configuration
            .start_screen()
            .unwrap()
            .name(),
        "Overview"
    );
}

#[test]
fn floating_screen_buffers_show_active_membership_and_sync_sparse_overrides() {
    let mut app = application();
    app.screens[0].layout = LayoutSpec::new(GridSpec::rows(&[&["table"]]));
    app.screens[0] = app.screens[0].clone().with_floating(&["notes"]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let sibling = "// retain sibling\npane café {title:'Coffee'}\n";
    fs::write(&path, sibling).unwrap();
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Screen("Overview".into()), None)
        .unwrap();
    let active = fs::read_to_string(buffer.path()).unwrap();
    let parsed = parse("draft", &active).unwrap();
    let screen = &parsed.overrides.screens[0];
    assert_eq!(
        screen.settings.floating.as_ref().unwrap().value[0].value,
        "notes"
    );
    assert!(screen.settings.panes.contains_key("notes"));
    assert!(!buffer.sync(&app).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), sibling);
    write(&buffer, "screen Overview {floating:['café']}");
    assert!(buffer.sync(&app).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with(sibling));
    let parsed = parse("user", &saved).unwrap();
    assert!(parsed.overrides.screens[0].layout.is_none());
    assert!(parsed.overrides.screens[0].settings.panes.is_empty());
    write(&buffer, "screen Overview {floating:[]}");
    assert!(buffer.sync(&app).unwrap());
    assert_eq!(
        app.validate_file(&path)
            .unwrap()
            .configuration
            .screen("Overview")
            .unwrap()
            .layout()
            .floating()
            .map(|pane| pane.id)
            .collect::<Vec<_>>(),
        vec![crate::theme::THEMES, crate::pane::PANE_CHOOSER]
    );
    write(&buffer, "screen Overview {floating:['notes']}");
    assert!(buffer.sync(&app).unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("floating"));
    assert!(saved.starts_with(sibling));
    write(&buffer, "screen Overview {floating:['table']}");
    assert!(buffer.sync(&app).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
}
#[test]
fn floating_declarations_cannot_escape_screen_pane_edit_scope() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let mut buffer = app.prepare_buffer(&path, screen_pane(), None).unwrap();
    write(
        &buffer,
        "screen Overview {floating:['café'],panes:{table:{title:'Changed'}}}",
    );
    assert!(
        buffer
            .sync(&app)
            .unwrap_err()
            .message
            .contains("outside its edit scope")
    );
    assert!(!path.exists());
}

#[test]
fn focusable_settings_round_trip_through_effective_scoped_buffers() {
    let app = application();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ui.myr");
    let mut buffer = app
        .prepare_buffer(&path, EditScope::Pane("table".into()), Some("Overview"))
        .unwrap();
    let original = fs::read_to_string(buffer.path()).unwrap();
    assert!(original.contains("\"focusable\": true"));
    write(
        &buffer,
        &original.replace("\"focusable\": true", "\"focusable\": false"),
    );
    assert!(buffer.sync(&app).unwrap());
    let saved = parse("ui.myr", &fs::read_to_string(&path).unwrap()).unwrap();
    let patch = &saved.overrides.panes["table"].value;
    assert!(!patch.focusable.as_ref().unwrap().value);
    assert!(patch.border.is_none() && patch.title.is_none());
    assert!(
        !app.resolve(&saved.overrides)
            .unwrap()
            .screen("Overview")
            .unwrap()
            .pane(crate::focus::PaneId("table"))
            .unwrap()
            .focusable
            .value
    );
    write(&buffer, "pane table {}");
    assert!(buffer.sync(&app).unwrap());
    assert!(
        app.validate_file(&path)
            .unwrap()
            .configuration
            .screen("Overview")
            .unwrap()
            .pane(crate::focus::PaneId("table"))
            .unwrap()
            .focusable
            .value
    );
}

#[test]
fn navigation_settings_scoped_buffers_sync_without_pinning_inherited_values() {
    let app = application();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let sibling = "// keep\npane notes {border:false}\n";
    fs::write(&path, sibling).unwrap();
    let mut global = app
        .prepare_buffer(&path, EditScope::Application, None)
        .unwrap();
    assert!(
        fs::read_to_string(global.path())
            .unwrap()
            .contains("navigationKeys")
    );
    assert!(!global.sync(&app).unwrap());
    write(&global, "app {navigationKeys:'escapeEnter'}");
    assert!(global.sync(&app).unwrap());
    let mut screen = app
        .prepare_buffer(&path, EditScope::Screen("Overview".into()), None)
        .unwrap();
    assert!(
        fs::read_to_string(screen.path())
            .unwrap()
            .contains("backToParent")
    );
    assert!(!screen.sync(&app).unwrap());
    write(&screen, "screen Overview {backToParent:false}");
    assert!(screen.sync(&app).unwrap());
    let config = app.validate_file(&path).unwrap().configuration;
    assert_eq!(
        config.app().navigation_keys.value,
        myr_layout::NavigationKeys::EscapeEnter
    );
    assert!(!config.screen("Overview").unwrap().back_to_parent().value);
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.starts_with(sibling));
    let mut pane = app
        .prepare_buffer(
            &path,
            EditScope::ScreenPane {
                screen: "Overview".into(),
                pane: "notes".into(),
            },
            None,
        )
        .unwrap();
    write(&pane, "screen Overview {backToParent:true}");
    assert!(pane.sync(&app).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
}
