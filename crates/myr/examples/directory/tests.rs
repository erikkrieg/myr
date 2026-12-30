use super::*;
use myr::{
    event::{Event, KeyCode, KeyEvent, KeyModifiers},
    render::Surface,
    terminal::{self, Application, ConfiguredApplication},
    theme::BuiltinTheme,
};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

const PEOPLE: PaneId = PaneId("people");
const COMMANDS: PaneId = PaneId("commands");

fn ready(path: Option<PathBuf>) -> impl ConfiguredApplication + AsMut<Directory> {
    let mut app = directory().unwrap().build(path).unwrap();
    app.initialize().unwrap();
    app
}

fn draw(app: &mut impl ConfiguredApplication) -> String {
    let mut terminal = Surface::new(80, 20);
    terminal.draw(|frame| terminal::draw(app, frame));
    terminal.text()
}

fn key(app: &mut impl ConfiguredApplication, code: KeyCode) {
    terminal::dispatch(app, Event::Key(code.into()));
}

fn type_keys(app: &mut impl ConfiguredApplication, text: &str) {
    for ch in text.chars() {
        key(app, KeyCode::Char(ch));
    }
}

#[test]
fn details_follow_selection_and_empty_results() {
    let mut app = ready(None);
    let first = draw(&mut app);
    for label in ["People", "Details", "Note for Ada", "Review the release"] {
        assert!(first.contains(label), "{first}");
    }
    type_keys(&mut app, "j");
    assert!(draw(&mut app).contains("Check the icons"));
    type_keys(&mut app, "/zzz");
    let empty = draw(&mut app);
    assert!(empty.contains("No matching person"));
    assert!(!empty.contains("Check the icons"));
    key(&mut app, KeyCode::Esc);
    assert!(draw(&mut app).contains("Note for Bo"));
}

fn designers(app: &mut (impl ConfiguredApplication + AsMut<Directory>)) {
    draw(app);
    type_keys(app, "/design");
    key(app, KeyCode::Enter);
    assert_eq!(app.as_mut().table.rows().ids(), &[42, 83]);
    assert!(draw(app).contains("Note for Bo"));
}

#[test]
fn filter_and_copy_focused_and_marked_rows() {
    let mut app = ready(None);
    designers(&mut app);
    type_keys(&mut app, "y");
    assert_eq!(
        app.state().1.input.clipboard().take_copy().as_deref(),
        Some("Bo\tdesign")
    );
    type_keys(&mut app, " j ");
    assert!(draw(&mut app).contains("Note for Cy"));
    type_keys(&mut app, ":ya");
    assert_eq!(app.session().host.floating(), Some(COMMANDS));
    key(&mut app, KeyCode::Tab);
    assert!(draw(&mut app).contains(": yank"));
    key(&mut app, KeyCode::Enter);
    draw(&mut app);
    assert!(app.session().host.floating().is_none());
    assert!(app.state().1.focus.is_focused(PEOPLE));
    assert_eq!(
        app.state().1.input.clipboard().take_copy().as_deref(),
        Some("Bo\tdesign\nCy\tdesign")
    );
    draw(&mut app);
    assert!(app.state().1.input.clipboard().take_copy().is_none());
    key(&mut app, KeyCode::Esc);
    assert!(app.as_mut().table.rows().marked().is_empty());
    key(&mut app, KeyCode::Tab);
    assert!(app.state().1.focus.is_focused(DETAILS));
    assert!(draw(&mut app).contains("Note for Cy"));
}

fn draft(app: &mut (impl ConfiguredApplication + AsMut<Directory>)) {
    designers(app);
    type_keys(app, "j");
    key(app, KeyCode::Tab);
    assert!(app.state().1.focus.is_focused(DETAILS));
    type_keys(app, "i");
    let clear = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
    terminal::dispatch(app, Event::Key(clear));
    type_keys(app, "queue prints");
    key(app, KeyCode::Esc);
    assert!(!app.finished());
    let text = draw(app);
    assert!(
        text.contains("Note for Cy *") && text.contains("queue prints"),
        "{text}"
    );
}

#[test]
fn focus_and_save_a_note_by_person() {
    let mut app = ready(None);
    draft(&mut app);
    type_keys(&mut app, "ph");
    key(&mut app, KeyCode::Enter);
    assert!(app.state().1.focus.is_focused(PEOPLE));
    type_keys(&mut app, "k");
    let bo = draw(&mut app);
    assert!(bo.contains("Check the icons") && !bo.contains("queue prints"));
    type_keys(&mut app, "j");
    key(&mut app, KeyCode::Enter);
    assert!(app.state().1.focus.is_focused(DETAILS));
    assert!(draw(&mut app).contains("queue prints"));
    type_keys(&mut app, ":w");
    key(&mut app, KeyCode::Enter);
    assert!(!draw(&mut app).contains("Note for Cy *"));
    let note = app.as_mut().current_note().unwrap();
    assert_eq!(note.form.value(people::NOTE), Some("queue prints"));
    assert!(!note.is_dirty());
    type_keys(&mut app, "q");
    assert!(app.finished());
}

fn next_reload(app: &mut impl ConfiguredApplication) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !app.tick(Instant::now()) {
        assert!(
            Instant::now() < deadline,
            "Missing directory override update"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn reject_and_recover_with_a_live_draft() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("directory.myr");
    let mut app = ready(Some(path.clone()));
    next_reload(&mut app);
    draft(&mut app);

    fs::write(
        &path,
        "app { theme: 'paper' }\npane details { title: 'Handoff' }",
    )
    .unwrap();
    next_reload(&mut app);
    assert!(draw(&mut app).contains("Handoff"));
    assert_eq!(app.theme().palette(), BuiltinTheme::Paper.palette());
    assert!(draw(&mut app).contains("queue prints"));

    fs::write(&path, "app { theme: 'slate' }\nscreen home [people typo]").unwrap();
    next_reload(&mut app);
    let rejected = draw(&mut app);
    assert!(
        rejected.contains("Config error:") && rejected.contains("Handoff"),
        "{rejected}"
    );
    assert_eq!(app.theme().palette(), BuiltinTheme::Paper.palette());
    assert!(rejected.contains("Note for Cy *") && rejected.contains("queue prints"));

    fs::write(
        &path,
        "app { theme: 'slate' }\npane details { title: 'Ready' }",
    )
    .unwrap();
    next_reload(&mut app);
    let recovered = draw(&mut app);
    assert!(recovered.contains("Ready") && !recovered.contains("Config error:"));
    assert_eq!(app.theme().palette(), BuiltinTheme::Slate.palette());
    assert!(app.state().1.focus.is_focused(DETAILS));
    assert_eq!(app.as_mut().table.session.picker.query.value(), "design");
    assert!(recovered.contains("Note for Cy *") && recovered.contains("queue prints"));
    type_keys(&mut app, ":w");
    key(&mut app, KeyCode::Enter);
    assert!(!app.as_mut().current_note().unwrap().is_dirty());
    type_keys(&mut app, "q");
    assert!(app.finished());
}
