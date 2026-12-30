use super::*;
use crate::{focus::NavigationKeys, theme::BuiltinTheme};

fn files(root: &Path) -> ConfigFiles {
    ConfigFiles {
        app: root.join("ui.myr"),
        preferences: Some(root.join("preferences.myr")),
    }
}

fn definition() -> ApplicationDefinition {
    parse(
        "embedded.myr",
        "app {theme:'slate', navigationKeys:'shiftHjkl', custom:true} screen home [main]",
    )
    .unwrap()
    .application(&app().panes)
    .unwrap()
}

// Set the process-wide config root only in a child running this one test.
fn with_config_home(test: impl FnOnce(&Path)) {
    const CHILD: &str = "MYR_TEST_CONFIG_HOME";
    if let Some(root) = std::env::var_os(CHILD) {
        assert_eq!(std::env::var_os("XDG_CONFIG_HOME").as_ref(), Some(&root));
        return test(Path::new(&root));
    }
    let dir = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .env(CHILD, dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
}

#[test]
fn startup_uses_shared_preferences_without_creating_a_user_file() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let shared = files.preferences.as_ref().unwrap();
    fs::write(shared, "app {theme:'paper', navigationKeys:'hl'}").unwrap();
    let load = |files| ConfigRuntime::load_files(definition(), Some(files), None, true).unwrap();
    let runtime = load(files.clone());
    let settings = runtime.configuration().app();
    assert_eq!(settings.theme.value, BuiltinTheme::Paper.palette());
    assert_eq!(
        settings.theme_name.source.name,
        shared.display().to_string()
    );
    assert_eq!(settings.navigation_keys.value, NavigationKeys::Hl);
    assert_eq!(
        settings.custom.values.get("custom").unwrap().value,
        Value::Bool(true)
    );
    assert!(!files.app.exists());

    fs::write(&files.app, "app {theme:'terminal'}").unwrap();
    let runtime = load(files.clone());
    let settings = runtime.configuration().app();
    assert_eq!(settings.theme_name.layer, Layer::User);
    assert_eq!(settings.navigation_keys.layer, Layer::Preferences);
    let reload = definition().validate_file(&files).unwrap();
    assert_eq!(
        reload.configuration.app().navigation_keys,
        settings.navigation_keys
    );
    assert_eq!(reload.document.text, "app {theme:'terminal'}");
    let isolated = definition()
        .validate_file(ConfigFiles::isolated(&files.app))
        .unwrap();
    assert_eq!(
        isolated.configuration.app().navigation_keys.layer,
        Layer::Application
    );
    let isolated = load(ConfigFiles::isolated(&files.app));
    assert_eq!(
        isolated.configuration().app().navigation_keys.layer,
        Layer::Application
    );
    let disabled = ConfigRuntime::watched(definition(), None).unwrap();
    assert!(disabled.files().is_none());
    assert!(!disabled.request_reload());
    assert_eq!(disabled.configuration().app().theme_name.value, "slate");
}

#[test]
fn path_only_session_saves_stay_isolated_while_watched_runtime_uses_preferences() {
    with_config_home(|root| {
        let shared = root.join("myr/preferences.myr");
        fs::create_dir(root.join("myr")).unwrap();
        fs::write(&shared, "app {theme:'paper'}").unwrap();
        let path = ConfigArgs::new("notes").path.unwrap();
        assert_eq!(path, root.join("notes/ui.myr"));
        let app = definition();
        let config = app.resolve(&Overrides::default()).unwrap();
        let mut session = ConfigSession::new(app, config, Some(path.clone()), true);
        session
            .invoke(crate::keys::Action::Custom("navigationKeys"), "hl")
            .unwrap();
        let saved = session.take_update().unwrap();
        assert_eq!(saved.app().navigation_keys.value, NavigationKeys::Hl);
        assert_eq!(saved.app().theme_name.value, "slate");
        assert!(!fs::read_to_string(&path).unwrap().contains("theme"));

        let runtime = ConfigRuntime::watched(definition(), Some(path)).unwrap();
        assert_eq!(runtime.configuration().app().theme_name.value, "paper");
        assert_eq!(
            runtime.configuration().app().navigation_keys.value,
            NavigationKeys::Hl
        );
        assert_eq!(runtime.files().unwrap().preferences.as_ref(), Some(&shared));
    });
}

#[test]
fn invalid_preferences_report_their_own_location_and_block_writes() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let shared = files.preferences.as_ref().unwrap();
    let local = "app {theme:'paper', navigationKeys:'hl'}";
    fs::write(&files.app, local).unwrap();
    for invalid in [
        "app {",
        "app {startScreen:'home'}",
        "app {custom:false}",
        "app {theme:'unavailable'}",
        "app {themes:{}}",
        "app {graphics:'kitty'}",
        "app {navigationKeys:'unknown'}",
        "pane main {title:'override'}",
        "screen home [main]",
    ] {
        fs::write(shared, invalid).unwrap();
        let mut runtime =
            ConfigRuntime::load_files(definition(), Some(files.clone()), None, true).unwrap();
        let error = runtime.take_error().unwrap();
        assert_eq!(error.source.name, shared.display().to_string(), "{invalid}");
        assert_eq!(runtime.configuration().app().theme_name.value, "slate");
        assert_eq!(definition().validate_file(&files).unwrap_err(), error);
        assert_eq!(
            runtime.navigation_command("escapeEnter").unwrap_err(),
            error
        );
        assert_eq!(fs::read_to_string(&files.app).unwrap(), local);
        assert_eq!(fs::read_to_string(shared).unwrap(), invalid);
    }
}

#[test]
fn shared_theme_controls_which_palette_the_watcher_reads() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let shared = files.preferences.as_ref().unwrap();
    let palette = dir.path().join("dusk.json5");
    let definition = parse(
        &dir.path().join("embedded.myr").display().to_string(),
        "app {theme:'dusk', themes:{dusk:{file:'dusk.json5'}}} screen home [main]",
    )
    .unwrap()
    .application(&app().panes)
    .unwrap();
    fs::write(&palette, "{base:'slate'}").unwrap();
    fs::write(shared, "app {theme:'paper'}").unwrap();
    let mut runtime = ConfigRuntime::load_files(
        definition,
        Some(files.clone()),
        Some(WatchOptions {
            allow_initial_missing: true,
            poll_interval: None,
            debounce: Duration::ZERO,
        }),
        true,
    )
    .unwrap();
    assert_eq!(next(&mut runtime).unwrap().app().theme_name.value, "paper");
    fs::remove_file(&palette).unwrap();
    assert!(runtime.request_reload());
    assert_eq!(next(&mut runtime).unwrap().app().theme_name.value, "paper");
    fs::remove_file(shared).unwrap();
    assert!(runtime.request_reload());
    assert_eq!(
        next(&mut runtime).unwrap_err().source.name,
        palette.display().to_string()
    );
    fs::write(&palette, "{base:'lavender'}").unwrap();
    assert!(runtime.request_reload());
    assert_eq!(
        next(&mut runtime).unwrap().app().theme.value,
        BuiltinTheme::Lavender.palette()
    );
}

#[test]
fn watcher_follows_preference_creation_errors_recovery_and_removal() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let shared = files.preferences.as_ref().unwrap();
    let mut runtime = ConfigRuntime::load_files(
        definition(),
        Some(files.clone()),
        Some(WatchOptions {
            allow_initial_missing: true,
            debounce: Duration::from_millis(20),
            poll_interval: Some(Duration::from_millis(10)),
        }),
        true,
    )
    .unwrap();
    assert_eq!(next(&mut runtime).unwrap().app().theme_name.value, "slate");
    fs::write(shared, "app {theme:'paper'}").unwrap();
    let candidate = next(&mut runtime).unwrap();
    assert_eq!(candidate.app().theme_name.value, "paper");
    assert_eq!(runtime.configuration().app().theme_name.value, "slate");
    runtime.publish(candidate);
    fs::write(shared, "screen home [main]").unwrap();
    assert_eq!(
        next(&mut runtime).unwrap_err().source.name,
        shared.display().to_string()
    );
    assert_eq!(runtime.configuration().app().theme_name.value, "paper");
    fs::write(shared, "app {theme:'terminal', navigationKeys:'hl'}").unwrap();
    let candidate = next(&mut runtime).unwrap();
    assert_eq!(candidate.app().theme_name.value, "terminal");
    runtime.publish(candidate);
    fs::write(&files.app, "app {theme:'lavender'}").unwrap();
    let candidate = next(&mut runtime).unwrap();
    assert_eq!(candidate.app().theme_name.value, "lavender");
    assert_eq!(candidate.app().navigation_keys.value, NavigationKeys::Hl);
    fs::remove_file(shared).unwrap();
    let candidate = next(&mut runtime).unwrap();
    assert_eq!(candidate.app().theme_name.value, "lavender");
    assert_eq!(
        candidate.app().navigation_keys.value,
        NavigationKeys::ShiftHjkl
    );
}

#[test]
fn commands_revalidate_current_preferences_and_save_only_local_changes() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let shared = files.preferences.as_ref().unwrap();
    let mut runtime =
        ConfigRuntime::load_files(definition(), Some(files.clone()), None, true).unwrap();
    let prefs = "// Keep\napp {theme:'paper', navigationKeys:'hl'}";
    fs::write(shared, prefs).unwrap();
    runtime.navigation_command("escapeEnter").unwrap();
    let saved = next(&mut runtime).unwrap();
    assert_eq!(saved.app().theme_name.value, "paper");
    assert_eq!(
        saved.app().navigation_keys.value,
        NavigationKeys::EscapeEnter
    );
    assert!(!fs::read_to_string(&files.app).unwrap().contains("theme"));
    runtime.publish(saved);
    fs::write(&files.app, "// Keep this too\n").unwrap();
    choose_theme(&mut runtime, BuiltinTheme::Lavender, true);
    let saved = next(&mut runtime).unwrap();
    assert_eq!(saved.app().theme_name.value, "lavender");
    assert_eq!(saved.app().navigation_keys.value, NavigationKeys::Hl);
    let local = fs::read_to_string(&files.app).unwrap();
    assert!(local.contains("// Keep this too") && !local.contains("navigationKeys"));
    assert_eq!(fs::read_to_string(shared).unwrap(), prefs);
}

#[test]
fn scoped_edits_render_preferences_and_restore_inheritance() {
    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let shared = files.preferences.as_ref().unwrap();
    let prefs = "app {theme:'paper', navigationKeys:'hl'}";
    fs::write(shared, prefs).unwrap();
    fs::write(&files.app, "app {theme:'lavender'}").unwrap();
    let app = definition();
    let mut buffer = app
        .prepare_buffer(&files, EditScope::Application, None)
        .unwrap();
    let draft = fs::read_to_string(buffer.path()).unwrap();
    assert!(draft.contains("\"hl\""));
    fs::write(buffer.path(), draft.replace("lavender", "paper")).unwrap();
    assert!(buffer.sync(&app).unwrap());
    let saved = app.validate_file(&files).unwrap();
    assert_eq!(
        saved.configuration.app().theme_name.layer,
        Layer::Preferences
    );
    assert!(!saved.document.text.contains("theme"));
    assert!(!saved.document.text.contains("navigationKeys"));
    assert_eq!(fs::read_to_string(shared).unwrap(), prefs);
}

#[test]
fn app_commands_cannot_write_the_preferences_file_as_an_override() {
    let dir = tempfile::tempdir().unwrap();
    let mut files = files(dir.path());
    let shared = files.preferences.clone().unwrap();
    let prefs = "app {theme:'paper'}";
    fs::write(&shared, prefs).unwrap();
    let check = |files: &ConfigFiles| {
        let app = definition();
        assert!(app.save_theme(files, "slate").is_err());
        assert!(app.prepare_edit(files, EditScope::Application).is_err());
        assert!(app.prepare_buffer(files, EditScope::File, None).is_err());
        assert_eq!(fs::read_to_string(&shared).unwrap(), prefs);
    };
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&shared, &files.app).unwrap();
        check(&files);
    }
    files.app = shared.clone();
    check(&files);
}

#[cfg(unix)]
#[test]
fn isolated_edits_protect_existing_and_dangling_shared_symlink_targets() {
    use std::os::unix::fs::symlink;

    with_config_home(|root| {
        let shared = root.join("myr/preferences.myr");
        fs::create_dir(root.join("myr")).unwrap();
        let target = root.join("profile/other.myr");
        let alias = root.join("custom.myr");
        symlink("profile/other.myr", &alias).unwrap();
        let app = definition();
        let mut draft = app
            .prepare_buffer(&target, EditScope::Application, None)
            .unwrap();
        fs::write(draft.path(), "app {theme:'terminal'}").unwrap();
        symlink("../custom.myr", &shared).unwrap();
        let check = || {
            for path in [&target, &alias, &shared] {
                let files = ConfigFiles::isolated(path);
                assert!(app.save_theme(&files, "slate").is_err());
                assert!(
                    app.save_navigation_keys(&files, NavigationKeys::Hl)
                        .is_err()
                );
                assert!(app.prepare_edit(&files, EditScope::Application).is_err());
                assert!(app.prepare_buffer(&files, EditScope::File, None).is_err());
            }
        };
        check();
        assert!(draft.sync(&app).is_err());
        assert!(!target.parent().unwrap().exists());
        fs::create_dir(root.join("profile")).unwrap();
        let text = "app {theme:'paper'}";
        fs::write(&target, text).unwrap();
        check();
        assert_eq!(fs::read_to_string(&shared).unwrap(), text);
        assert!(shared.is_symlink() && alias.is_symlink());

        fs::remove_file(&shared).unwrap();
        let recovery = root.join("recovery");
        symlink(recovery.join("ui.myr"), &shared).unwrap();
        assert!(
            app.prepare_recoverable_buffer(&target, EditScope::File, None, &recovery)
                .is_err()
        );
        assert!(!recovery.exists());
    });
}

#[test]
fn recovery_cannot_create_a_draft_at_the_shared_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("recovery");
    let files = ConfigFiles {
        app: dir.path().join("ui.myr"),
        preferences: Some(root.join("ui.myr")),
    };
    assert!(
        definition()
            .prepare_recoverable_buffer(files, EditScope::File, None, &root)
            .is_err()
    );
    assert!(!root.exists());
}

#[cfg(unix)]
#[test]
fn redirected_shared_links_block_recovery_writes_and_discard() {
    with_config_home(|root| {
        let shared = root.join("myr/preferences.myr");
        fs::create_dir(root.join("myr")).unwrap();
        let recovery = root.join("recovery");
        let app = definition();
        let path = root.join("custom.myr");
        let mut buffer = app
            .prepare_recoverable_buffer(&path, EditScope::Application, None, &recovery)
            .unwrap();
        fs::write(buffer.path(), "app {theme:'terminal'}").unwrap();
        let state = recovery.join("state.json");
        let metadata = fs::read(&state).unwrap();
        std::os::unix::fs::symlink(&state, &shared).unwrap();
        assert!(buffer.sync(&app).is_err());
        assert!(!path.exists());
        drop(buffer);
        let mut editor = ConfigEditor::with_recovery(&recovery);
        assert!(editor.discard().is_err());
        assert_eq!(fs::read(&shared).unwrap(), metadata);
        fs::remove_file(&shared).unwrap();
        editor.discard().unwrap();
        assert!(!state.exists());
    });
}

#[test]
fn recovery_keeps_shared_and_isolated_drafts_separate() {
    for use_shared in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let files = files(dir.path());
        let shared = files.preferences.as_ref().unwrap();
        let isolated = ConfigFiles::isolated(&files.app);
        let (original, other, profile) = if use_shared {
            (&files, &isolated, "\"hl\"")
        } else {
            (&isolated, &files, "\"shiftHjkl\"")
        };
        fs::write(shared, "app {theme:'paper', navigationKeys:'hl'}").unwrap();
        let app = definition();
        let root = dir.path().join("recovery");
        let open = |selection: &ConfigFiles| {
            app.prepare_recoverable_buffer(selection, EditScope::Application, None, &root)
        };
        let buffer = open(original).unwrap();
        let path = buffer.path();
        let draft = fs::read_to_string(&path).unwrap();
        assert!(draft.contains(profile));
        let edit = draft.replace(profile, "\"escapeEnter\"");
        fs::write(&path, &edit).unwrap();
        drop(buffer);
        let state = root.join("state.json");
        let metadata = fs::read(&state).unwrap();
        assert!(open(other).unwrap_err().message.contains("preferences"));
        assert_eq!(fs::read(&state).unwrap(), metadata);
        assert_eq!(fs::read_to_string(&path).unwrap(), edit);
        assert!(!files.app.exists());
        fs::write(shared, "app {theme:'lavender'}").unwrap();
        assert!(open(original).unwrap().sync(&app).unwrap());
        let saved = app.validate_file(original).unwrap();
        assert_eq!(
            saved.configuration.app().navigation_keys.value,
            NavigationKeys::EscapeEnter
        );
        assert!(!saved.document.text.contains("theme"));
    }
}

#[cfg(unix)]
#[test]
fn recovery_checks_both_the_selected_preferences_link_and_its_target() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let files = files(dir.path());
    let link = files.preferences.as_ref().unwrap();
    let target = dir.path().join("first.myr");
    fs::write(&target, "app {theme:'paper'}").unwrap();
    symlink(&target, link).unwrap();
    let app = definition();
    let root = dir.path().join("recovery");
    let open = |selection: &ConfigFiles| {
        app.prepare_recoverable_buffer(selection, EditScope::Application, None, &root)
    };
    let mut buffer = open(&files).unwrap();
    let draft = buffer.path();
    let edit = "app {theme:'terminal'}";
    fs::write(&draft, edit).unwrap();
    let state = root.join("state.json");
    let metadata = fs::read(&state).unwrap();
    fs::remove_file(link).unwrap();
    symlink(dir.path().join("second.myr"), link).unwrap();
    assert!(buffer.sync(&app).is_err());
    drop(buffer);
    assert!(open(&files).is_err());
    assert!(
        open(&ConfigFiles {
            app: files.app.clone(),
            preferences: Some(target.clone())
        })
        .is_err()
    );
    assert_eq!(fs::read(&state).unwrap(), metadata);
    assert_eq!(fs::read_to_string(&draft).unwrap(), edit);
    assert!(!files.app.exists());
    fs::remove_file(link).unwrap();
    symlink(&target, link).unwrap();
    assert!(open(&files).unwrap().sync(&app).unwrap());
    assert_eq!(fs::read_to_string(&target).unwrap(), "app {theme:'paper'}");
}
