use super::*;
use model::Repository;
use myr::{
    event::{Event, KeyEvent},
    render::Surface,
    selection::Motion,
};

fn loaded(data: &mut Data, repository: &Repository, query: Query) {
    let Job::Read { request, .. } = data.refresh(query).unwrap() else {
        panic!()
    };
    assert!(
        data.complete(Reply::Read {
            query,
            request,
            result: Ok(repository.report(query))
        })
        .is_some()
    );
}
fn operation(data: &mut Data, record: Record) -> OperationId {
    let Job::Save { operation, .. } = data.save(record).unwrap() else {
        panic!()
    };
    operation
}
fn app() -> App {
    let mut app = App::new(false);
    app.data = Data::default();
    for query in [Query::All, Query::Priority] {
        loaded(&mut app.data, &Repository::default(), query);
    }
    app.project();
    app
}
fn draw(app: &mut App, width: u16) -> String {
    let mut terminal = Surface::new(width, 30);
    terminal.draw(|frame| app.draw(frame));
    terminal.text()
}

fn type_keys(app: &mut App, keys: &str) {
    for key in keys.chars() {
        app.event(Event::Key(KeyCode::Char(key).into()));
    }
}

#[test]
fn shared_query_coalesces_consumers_and_query_keys_isolate_late_reads() {
    let mut data = Data::default();
    let Job::Read { request: all, .. } = data.refresh(Query::All).unwrap() else {
        panic!()
    };
    assert!(data.refresh(Query::All).is_none());
    let Job::Read {
        request: priority, ..
    } = data.refresh(Query::Priority).unwrap()
    else {
        panic!()
    };
    let repository = Repository::default();
    data.complete(Reply::Read {
        query: Query::Priority,
        request: priority,
        result: Ok(repository.report(Query::Priority)),
    });
    data.complete(Reply::Read {
        query: Query::All,
        request: all,
        result: Ok(repository.report(Query::All)),
    });
    assert_eq!(data.reads_started, 2);
    let all = data.queries[&Query::All].value().unwrap();
    let priority = data.queries[&Query::Priority].value().unwrap();
    assert_eq!(
        (
            all.records.len(),
            all.records.iter().map(|r| r.hours).sum::<u32>()
        ),
        (40, 1640)
    );
    assert_eq!(
        (
            priority.records.len(),
            priority.records.iter().map(|r| r.hours).sum::<u32>()
        ),
        (20, 800)
    );
}

#[test]
fn save_updates_all_query_consumers_and_invalidates_older_reads() {
    let mut data = Data::default();
    let mut repository = Repository::default();
    for query in [Query::All, Query::Priority] {
        loaded(&mut data, &repository, query);
    }
    let Job::Read { request, .. } = data.refresh(Query::All).unwrap() else {
        panic!()
    };
    let old = repository.report(Query::All);
    let mut record = old.records[0].clone();
    record.hours = 12;
    let op = operation(&mut data, record.clone());
    assert!(data.save(record.clone()).is_err());
    let saved = repository.save(record).unwrap();
    assert!(
        data.complete(Reply::Saved {
            operation: op,
            result: Ok(saved.clone())
        })
        .is_some()
    );
    assert!(
        data.complete(Reply::Read {
            query: Query::All,
            request,
            result: Ok(old)
        })
        .is_none()
    );
    assert!(
        data.complete(Reply::Saved {
            operation: op,
            result: Ok(saved)
        })
        .is_none()
    );
    assert_eq!(
        data.queries[&Query::All]
            .value()
            .unwrap()
            .records
            .iter()
            .map(|r| r.hours)
            .sum::<u32>(),
        1650
    );
    assert_eq!(
        data.queries[&Query::Priority]
            .value()
            .unwrap()
            .records
            .iter()
            .map(|r| r.hours)
            .sum::<u32>(),
        810
    );
    assert!(!data.saving());
}

#[test]
fn failed_refresh_retains_shared_data_and_can_retry() {
    let mut data = Data::default();
    loaded(&mut data, &Repository::default(), Query::All);
    let Job::Read { request, .. } = data.refresh(Query::All).unwrap() else {
        panic!()
    };
    data.complete(Reply::Read {
        query: Query::All,
        request,
        result: Err("Read failed".into()),
    });
    assert_eq!(data.queries[&Query::All].value().unwrap().records.len(), 40);
    assert_eq!(data.queries[&Query::All].error(), Some("Read failed"));
    assert!(data.refresh(Query::All).is_some());
}

#[test]
fn service_preserves_revision_conflicts_without_any_ui() {
    let mut repository = Repository::default();
    let mut first = repository.report(Query::All).records[0].clone();
    let mut stale = first.clone();
    first.name = "Saved title".into();
    stale.name = "Other draft".into();
    repository.save(first).unwrap();
    assert!(
        repository
            .save(stale)
            .unwrap_err()
            .contains("Revision conflict")
    );
    assert_eq!(repository.report(Query::All).records[0].name, "Saved title");
}

#[test]
fn refresh_preserves_filter_selection_focus_and_independent_scroll() {
    let mut app = app();
    draw(&mut app, 120);
    let page = &mut app.router.current_mut().state;
    page.table.picker.query = myr::input::TextInput::new("Project");
    page.table.picker.refresh();
    page.table.picker.rows.select(&25);
    page.summary.scroll(5);
    page.focus = SUMMARY;
    let offset = page.summary.offset();
    let Job::Read { request, .. } = app.data.refresh(Query::All).unwrap() else {
        panic!()
    };
    app.complete(Reply::Read {
        query: Query::All,
        request,
        result: Ok(Repository::default().report(Query::All)),
    });
    let page = &app.router.current().state;
    assert_eq!(page.table.picker.rows.current(), Some(&25));
    assert_eq!(page.table.picker.query.value(), "Project");
    assert_eq!(page.summary.offset(), offset);
    assert!(offset > 0);
    assert_eq!(page.focus, SUMMARY);
    for width in [80, 120] {
        let text = draw(&mut app, width);
        assert!(text.contains("snapshot 1"));
        assert!(!text.contains("Failed"));
    }
}

#[test]
fn save_after_navigation_updates_data_and_origin_but_preserves_other_dirty_draft() {
    let mut app = app();
    let mut repository = Repository::default();
    app.edit();
    let origin = app.router.current_id();
    let mut record = repository.report(Query::All).records[0].clone();
    record.name = "Saved from all".into();
    let op = operation(&mut app.data, record.clone());
    let draft = app.router.current_mut().state.draft.as_mut().unwrap();
    draft.pending = Some(op);
    draft.close_after_save = true;
    app.navigate(Query::Priority);
    app.edit();
    let draft = app.router.current_mut().state.draft.as_mut().unwrap();
    draft.form.form.insert(NAME, " unsaved");
    let draft_value = draft.form.form.value(NAME).unwrap().to_owned();
    app.complete(Reply::Saved {
        operation: op,
        result: repository.save(record),
    });
    assert_eq!(app.query(), Query::Priority);
    assert!(app.editor);
    let draft = app.router.current().state.draft.as_ref().unwrap();
    assert_eq!(draft.form.form.value(NAME), Some(draft_value.as_str()));
    assert_eq!(draft.base.revision, 1);
    assert_eq!(
        app.data.queries[&Query::Priority].value().unwrap().records[0].name,
        "Saved from all"
    );
    let origin = app
        .router
        .screen_mut(origin)
        .unwrap()
        .state
        .draft
        .as_ref()
        .unwrap();
    assert_eq!(origin.base.revision, 2);
    assert_eq!(origin.message, "Saved revision 2");
}

#[test]
fn missing_feedback_target_cannot_discard_a_successful_write() {
    let mut app = app();
    let mut repository = Repository::default();
    let Job::Read { request, .. } = app.data.refresh(Query::All).unwrap() else {
        panic!()
    };
    let stale = repository.report(Query::All);
    let mut record = stale.records[0].clone();
    record.hours = 99;
    type_keys(&mut app, "2e");
    let origin = app.router.current_id();
    let draft = app.router.current_mut().state.draft.as_mut().unwrap();
    draft.form.form.set_value(HOURS, "99").unwrap();
    let op = operation(&mut app.data, record.clone());
    draft.pending = Some(op);
    draft.close_after_save = true;
    let saved = repository.save(record).unwrap();
    type_keys(&mut app, "b");
    // Detach the originating editor while the application still owns the operation.
    app.router.screen_mut(origin).unwrap().state.draft = None;
    type_keys(&mut app, "2e");
    assert!(app.router.screen_mut(origin).is_none());
    let visit = app.router.current_id();
    let draft = app.router.current_mut().state.draft.as_mut().unwrap();
    draft.form.form.insert(NAME, " local");
    let local = draft.form.form.value(NAME).unwrap().to_owned();
    assert!(app.complete(Reply::Saved {
        operation: op,
        result: Ok(saved.clone()),
    }));
    assert!(!app.complete(Reply::Read {
        query: Query::All,
        request,
        result: Ok(stale),
    }));
    assert_eq!(
        app.data.queries[&Query::All].value().unwrap().records[0].hours,
        99
    );
    let Job::Read { request, .. } = app.data.refresh(Query::All).unwrap() else {
        panic!()
    };
    assert!(!app.complete(Reply::Saved {
        operation: op,
        result: Ok(saved),
    }));
    assert!(app.data.queries[&Query::All].loading());
    assert!(app.complete(Reply::Read {
        query: Query::All,
        request,
        result: Ok(repository.report(Query::All)),
    }));
    assert_eq!(app.router.current_id(), visit);
    assert!(app.editor);
    let draft = app.router.current().state.draft.as_ref().unwrap();
    assert_eq!(draft.form.form.value(NAME), Some(local.as_str()));
    assert_eq!(draft.base.revision, 1);
    assert!(draft.message.is_empty());
    assert_eq!(
        app.data.queries[&Query::Priority].value().unwrap().records[0].hours,
        99
    );
}

#[test]
fn forward_recovers_the_protected_draft_and_allows_discard_then_branch() {
    let mut app = app();
    let root = app.router.current_id();
    type_keys(&mut app, "2");
    let visit = app.router.current_id();
    type_keys(&mut app, "ei");
    app.event(Event::Key(KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    )));
    type_keys(&mut app, "Priority draft");
    app.event(Event::Key(KeyCode::Esc.into()));
    type_keys(&mut app, "b2");
    assert_eq!(app.router.current_id(), root);
    assert_eq!(app.router.history().count(), 2);
    assert!(draw(&mut app, 80).contains("Draft protected · f Forward"));
    type_keys(&mut app, "f");
    assert_eq!(app.router.current_id(), visit);
    assert!(app.editor);
    let text = draw(&mut app, 80);
    assert!(text.contains("Priority draft"));
    assert!(text.contains("Unsaved changes"));
    assert!(!text.contains("Draft protected"));
    type_keys(&mut app, "Db2");
    assert_eq!(app.query(), Query::Priority);
    assert!(app.router.screen_mut(visit).is_none());
    assert!(app.router.current().state.draft.is_none());
}

#[test]
fn forward_restores_a_late_failure_and_retry_releases_the_branch() {
    let mut app = app();
    app.navigate(Query::Priority);
    let visit = app.router.current_id();
    app.edit();
    let draft = app.router.current_mut().state.draft.as_mut().unwrap();
    draft.form.form.set_value(NAME, "").unwrap();
    let mut record = draft.base.clone();
    record.name.clear();
    let mut repository = Repository::default();
    type_keys(&mut app, "s");
    let draft = app.router.current().state.draft.as_ref().unwrap();
    let first = draft.pending.unwrap();
    type_keys(&mut app, "Db2");
    assert!(draw(&mut app, 120).contains("f Forward"));
    assert!(app.complete(Reply::Saved {
        operation: first,
        result: repository.save(record.clone()),
    }));
    assert!(!draw(&mut app, 120).contains("Name is required"));
    type_keys(&mut app, "f");
    assert_eq!(app.router.current_id(), visit);
    assert!(draw(&mut app, 120).contains("Name is required"));
    record.name = "Recovered".into();
    type_keys(&mut app, "iRecovered");
    app.event(Event::Key(KeyCode::Esc.into()));
    type_keys(&mut app, "s");
    let draft = app.router.current().state.draft.as_ref().unwrap();
    let retry = draft.pending.unwrap();
    assert_ne!(first, retry);
    assert!(!app.complete(Reply::Saved {
        operation: first,
        result: Err("Duplicate".into()),
    }));
    let draft = app.router.current().state.draft.as_ref().unwrap();
    assert_eq!(draft.pending, Some(retry));
    assert!(app.complete(Reply::Saved {
        operation: retry,
        result: repository.save(record),
    }));
    assert!(draw(&mut app, 120).contains("Saved revision 2"));
    type_keys(&mut app, "b2");
    assert!(app.router.screen_mut(visit).is_none());
    assert!(draw(&mut app, 120).contains("Recovered"));
}

#[test]
fn failed_save_feedback_stays_with_its_original_draft() {
    let mut app = app();
    app.edit();
    let origin = app.router.current_id();
    let draft = app.router.current_mut().state.draft.as_mut().unwrap();
    draft.form.form.insert(NAME, " draft");
    let record = draft.base.clone();
    let op = operation(&mut app.data, record);
    draft.pending = Some(op);
    app.navigate(Query::Priority);
    app.complete(Reply::Saved {
        operation: op,
        result: Err("Save failed".into()),
    });
    assert!(app.router.current().state.draft.is_none());
    let draft = app
        .router
        .screen_mut(origin)
        .unwrap()
        .state
        .draft
        .as_ref()
        .unwrap();
    assert!(draft.form.form.is_dirty());
    assert_eq!(draft.message, "Save failed");
    assert!(draft.pending.is_none());
}

#[test]
fn history_restores_each_views_selection() {
    let mut app = app();
    app.router
        .current_mut()
        .state
        .table
        .picker
        .rows
        .move_cursor(Motion::Down(7));
    let selection = app
        .router
        .current()
        .state
        .table
        .picker
        .rows
        .current()
        .copied();
    app.navigate(Query::Priority);
    app.router
        .current_mut()
        .state
        .table
        .picker
        .rows
        .move_cursor(Motion::Down(2));
    app.router.back();
    app.project();
    assert_eq!(app.query(), Query::All);
    assert_eq!(
        app.router
            .current()
            .state
            .table
            .picker
            .rows
            .current()
            .copied(),
        selection
    );
}

#[test]
fn editor_mode_and_pending_write_shutdown_match_the_active_interaction() {
    let mut app = app();
    app.edit();
    app.event(Event::Key(KeyCode::Char('i').into()));
    let text = draw(&mut app, 80);
    let indicators: Vec<_> = text
        .lines()
        .filter(|line| line.contains("INSERT"))
        .collect();
    assert_eq!(indicators.len(), 3);
    assert!(indicators[0].contains("edit project"));
    assert!(indicators[1].contains("name"));
    assert_eq!(indicators[2].trim(), "INSERT");
    app.event(Event::Key(KeyCode::Esc.into()));
    assert!(!draw(&mut app, 80).contains("INSERT"));
    let mut repository = Repository::default();
    let record = repository.report(Query::All).records[0].clone();
    let op = operation(&mut app.data, record.clone());
    app.event(Event::Key(KeyCode::Char('q').into()));
    assert!(!app.finished());
    app.complete(Reply::Saved {
        operation: op,
        result: repository.save(record),
    });
    assert!(app.finished());
}
