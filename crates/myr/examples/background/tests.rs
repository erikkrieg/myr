use super::*;
use std::sync::mpsc::{self, Receiver, Sender};

fn controlled_app() -> (App, Receiver<Job>, Sender<Reply>) {
    let mut app = App::new(false);
    let (send, jobs) = mpsc::channel();
    let (replies, receive) = mpsc::channel();
    app.worker = Worker { send, receive };
    (app, jobs, replies)
}

fn submit(app: &mut App, jobs: &Receiver<Job>) -> (RequestId, Record) {
    let Page::Edit { form, .. } = &mut app.router.current_mut().state else {
        panic!("Expected an editor")
    };
    form.insert(NAME, " draft");
    app.save();
    let Job::Save {
        request, record, ..
    } = jobs.try_recv().unwrap()
    else {
        panic!("Expected a write")
    };
    (request, record)
}

#[test]
fn missing_origin_still_publishes_once_and_invalidates_older_reads() {
    let (mut app, jobs, replies) = controlled_app();
    app.navigate(Route::Edit(1, LoadCommands::Pane));
    let origin = app.router.current_id();
    let (write, mut saved) = submit(&mut app, &jobs);
    saved.revision = 2;
    let old = app.cache[&1].clone();

    // Simulate a host detaching the editor while the service still owns the write.
    app.router.current_mut().state = Page::edit(old.clone());
    assert!(app.router.back());
    app.navigate(Route::Record(1, LoadCommands::Pane));
    assert!(app.router.screen_mut(origin).is_none());
    app.action(Action::Custom("quit"));
    assert!(!app.finished());
    let Job::Load { request, .. } = jobs.try_recv().unwrap() else {
        panic!("Expected a read")
    };
    let later = app.router.current_id();
    replies
        .send(Reply::Saved(write, Ok(saved.clone())))
        .unwrap();
    replies
        .send(Reply::Loaded(request, Ok(old.clone())))
        .unwrap();
    assert!(app.replies());
    assert!(app.writes.pending().is_none());
    assert_eq!(app.cache[&1].revision, 2);
    assert_eq!(app.router.current_id(), later);
    assert!(app.message.is_empty());
    replies.send(Reply::Loaded(request, Ok(old))).unwrap();
    assert!(!app.replies());
    let Page::Record { data, .. } = &mut app.router.current_mut().state else {
        panic!("Expected the later record visit")
    };
    assert_eq!(data.value().unwrap().name, saved.name);
    assert!(!data.loading());
    data.begin();
    replies.send(Reply::Saved(write, Ok(saved))).unwrap();
    assert!(!app.replies());
    let Page::Record { data, .. } = &app.router.current().state else {
        unreachable!()
    };
    assert!(data.loading(), "Duplicate must not invalidate a newer read");
    assert_eq!(app.cache[&1].revision, 2);
}

#[test]
fn late_failure_and_retry_feedback_belong_only_to_the_submitting_editor() {
    let (mut app, jobs, replies) = controlled_app();
    app.navigate(Route::Edit(1, LoadCommands::Pane));
    let origin = app.router.current_id();
    let (first, stale) = submit(&mut app, &jobs);
    app.navigate(Route::List);
    app.navigate(Route::Edit(1, LoadCommands::Pane));
    let later = app.router.current_id();
    replies
        .send(Reply::Saved(first, Err("Failed".into())))
        .unwrap();
    assert!(app.replies());
    assert!(app.message.is_empty());
    let Page::Edit { feedback, .. } = &app.router.current().state else {
        unreachable!()
    };
    assert!(feedback.is_empty());
    assert!(app.router.jump(origin));
    let Page::Edit {
        feedback,
        form,
        saving,
        ..
    } = &app.router.current().state
    else {
        unreachable!()
    };
    assert_eq!(feedback, "Failed");
    assert!(saving.is_none());
    assert_eq!(form.value(NAME), Some(stale.name.as_str()));
    let (retry, mut saved) = submit(&mut app, &jobs);
    replies.send(Reply::Saved(first, Ok(stale))).unwrap();
    assert!(!app.replies());
    assert_eq!(app.writes.pending().unwrap().id, retry);
    assert_eq!(app.cache[&1].revision, 1);
    assert!(app.router.jump(later));
    saved.revision = 2;
    replies.send(Reply::Saved(retry, Ok(saved))).unwrap();
    assert!(app.replies());
    assert_eq!(app.router.current_id(), later);
    assert!(app.message.is_empty());
    let Page::Edit {
        feedback, record, ..
    } = &app.router.current().state
    else {
        unreachable!()
    };
    assert!(feedback.is_empty());
    assert_eq!(record.revision, 2);
    assert!(app.router.jump(origin));
    let Page::Edit { feedback, form, .. } = &app.router.current().state else {
        unreachable!()
    };
    assert_eq!(feedback, "Saved revision 2");
    assert!(!form.is_dirty());
}
