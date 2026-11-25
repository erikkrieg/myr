use super::*;
use myr::{
    commands::{Command, Commands},
    loading::{LoadStatus, LoadingIndicator},
    pane::Pane,
    request::{RefreshTarget, Resource},
};
use std::time::UNIX_EPOCH;

#[test]
fn load_timing_tracks_only_current_success_and_indicator_stops_on_completion() {
    let mut resource = Resource::<&str>::default();
    let start = Instant::now();
    let wall = UNIX_EPOCH + Duration::from_secs(100);
    assert!(LoadingIndicator::for_resource(&resource).is_none());
    let old = resource.begin_at(start);
    let current = resource.begin_at(start + Duration::from_secs(1));
    assert!(!resource.complete_at(old, Ok("old"), wall));
    assert_eq!(
        resource.loading_since(),
        Some(start + Duration::from_secs(1))
    );
    assert_eq!(resource.last_loaded_at(), None);
    assert!(resource.complete_at(current, Ok("fresh"), wall));
    assert_eq!(resource.last_loaded_at(), Some(wall));
    assert!(LoadingIndicator::for_resource(&resource).is_none());
    for result in ["fail", "cancel"] {
        let id = resource.begin_at(start + Duration::from_secs(2));
        let label = LoadingIndicator::for_resource(&resource)
            .unwrap()
            .line(start + Duration::from_secs(4), Theme::new(true));
        assert!(label.to_string().contains("Refreshing 2s"));
        if result == "fail" {
            resource.complete_at(id, Err("offline".into()), wall + Duration::from_secs(2));
        } else {
            resource.cancel();
        }
        assert_eq!(resource.last_loaded_at(), Some(wall));
        assert!(LoadingIndicator::for_resource(&resource).is_none());
        assert_eq!(resource.value(), Some(&"fresh"));
    }
    resource.replace("saved");
    assert_eq!(
        resource.last_loaded_at(),
        None,
        "A model replacement isn't a successful read"
    );
}

#[test]
fn spinner_is_deterministic_and_pane_status_never_overlaps_its_title_or_body() {
    let start = Instant::now();
    let indicator = LoadingIndicator::new(start);
    assert_eq!(
        indicator.line(start, Theme::new(true)).to_string(),
        "⠋ Loading 0s"
    );
    assert_eq!(
        indicator
            .line(start + LoadingIndicator::INTERVAL, Theme::new(true))
            .to_string(),
        "⠙ Loading 0s"
    );
    assert_eq!(
        LoadingIndicator::new(start)
            .elapsed(false)
            .line(start, Theme::new(false))
            .to_string(),
        "⠋ Loading"
    );
    for color in [true, false] {
        for (width, focused) in [0, 1, 2, 3, 8, 20, 38, 80]
            .into_iter()
            .flat_map(|width| [(width, true), (width, false)])
        {
            let mut terminal = Terminal::new(TestBackend::new(width, 5)).unwrap();
            terminal
                .draw(|frame| {
                    let body = Pane::new("Record")
                        .focused(focused)
                        .title_right(indicator.line(start, Theme::new(color)))
                        .render(frame, frame.area(), Theme::new(color));
                    if !body.is_empty() {
                        assert!(body.right() <= width);
                        assert!(body.bottom() <= 5);
                    }
                })
                .unwrap();
            if width >= 38 {
                let row: String = (0..width)
                    .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
                    .collect();
                assert!(row.starts_with("┌ Record "));
                assert!(row.ends_with(" ⠋ Loading 0s ┐"), "{row}");
                let spinner = width - 14;
                assert_eq!(
                    terminal.backend().buffer()[(spinner, 0)].fg,
                    if color { Color::Blue } else { Color::Reset }
                );
                let label = &terminal.backend().buffer()[(spinner + 2, 0)];
                assert_eq!(label.fg, Color::Reset);
                assert!(!label.modifier.contains(Modifier::DIM));
                let elapsed = &terminal.backend().buffer()[(spinner + 10, 0)];
                assert_eq!(elapsed.fg, Color::Reset);
                assert!(elapsed.modifier.contains(Modifier::DIM));
                terminal
                    .draw(|frame| {
                        Pane::new("Record").render(frame, frame.area(), Theme::new(color));
                    })
                    .unwrap();
                let row: String = (0..width)
                    .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
                    .collect();
                assert!(!row.contains("Loading") && !row.contains("Loaded"));
            }
        }
    }
}

#[test]
fn refresh_alias_resolves_the_exact_registered_target_and_is_opt_in() {
    let other = PaneId("other");
    for target in [RefreshTarget::Pane(TABLE), RefreshTarget::Screen] {
        let command = Command::refresh(target);
        let commands = Commands::new(vec![command]).unwrap();
        for input in ["r", "refresh"] {
            let picker = commands.complete(&TextInput::new(input));
            assert_eq!(
                commands.entries()[*picker.rows.current().unwrap()].action,
                Action::Refresh(target)
            );
        }
        assert!(target.includes(TABLE));
        assert_eq!(target.includes(other), target == RefreshTarget::Screen);
    }
    let map = Keymap::new(Keymap::standard()).unwrap();
    assert!(
        map.active(context(Mode::Normal, Kind::Rows))
            .all(|b| !matches!(b.action, Action::Refresh(_)))
    );
    let map = Keymap::new(vec![
        Binding::new(
            vec![Key::char('r')],
            Action::Refresh(RefreshTarget::Pane(TABLE)),
            "Refresh",
        )
        .command_scope(myr::keys::CommandScope::Pane),
    ])
    .unwrap();
    let commands = map.command_catalog(
        context(Mode::Normal, Kind::Rows),
        myr::keys::CommandScope::Pane,
    );
    assert_eq!(commands.entries()[0].aliases, &["r"]);
}

#[test]
fn failed_status_is_static_red_and_retry_restores_normal_loading_text() {
    let start = Instant::now();
    for has_value in [false, true] {
        let mut resource = Resource::<&str>::default();
        if has_value {
            resource.replace("previous");
        }
        assert!(LoadStatus::for_resource(&resource).is_none());
        let id = resource.begin_at(start);
        resource.complete(id, Err("Could not load this record.".into()));
        let status = LoadStatus::for_resource(&resource).unwrap();
        assert_eq!(status.line(start, Theme::new(true)).to_string(), "! Failed");
        assert_eq!(
            status
                .line(start + Duration::from_secs(10), Theme::new(true))
                .to_string(),
            "! Failed"
        );
        assert_eq!(resource.value().is_some(), has_value);
        for (color, focused) in [(true, true), (true, false), (false, true), (false, false)] {
            let theme = Theme::new(color);
            let mut terminal = Terminal::new(TestBackend::new(40, 4)).unwrap();
            terminal
                .draw(|frame| {
                    Pane::new("Record")
                        .focused(focused)
                        .title_right(status.line(start, theme))
                        .render(frame, frame.area(), theme);
                })
                .unwrap();
            let row: String = (0..40)
                .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
                .collect();
            assert!(row.ends_with(" ! Failed ┐"), "{row}");
            for x in 30..38 {
                let cell = &terminal.backend().buffer()[(x, 0)];
                assert_eq!(cell.fg, if color { Color::Red } else { Color::Reset });
                assert!(!cell.modifier.contains(Modifier::DIM));
            }
        }
        let retry = resource.begin_at(start);
        let status = LoadStatus::for_resource(&resource)
            .unwrap()
            .line(start, Theme::new(true));
        assert_eq!(
            status.to_string(),
            if has_value {
                "⠋ Refreshing 0s"
            } else {
                "⠋ Loading 0s"
            }
        );
        resource.complete(retry, Ok("new"));
        assert!(LoadStatus::for_resource(&resource).is_none());
        let cancelled = resource.begin_at(start);
        resource.cancel();
        assert!(!resource.complete(cancelled, Err("late error".into())));
        assert!(LoadStatus::for_resource(&resource).is_none());
    }
}
