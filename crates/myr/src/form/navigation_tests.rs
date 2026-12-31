use super::*;
use crate::{
    Widget,
    widget::{Event, Outcome},
};
use crossterm::event::KeyModifiers;
use std::time::Instant;

const NAME: PaneId = PaneId("name");
const STATUS: PaneId = PaneId("status");
const NOTES: PaneId = PaneId("notes");
const SAVE: PaneId = PaneId("save");

fn session(mixed: bool) -> FormSession {
    let choices = SelectInput::new(
        vec![
            SelectOption::new("", "Clear"),
            SelectOption::new("1", "One"),
            SelectOption::new("2", "Two"),
        ],
        "1",
    )
    .unwrap();
    let status = Field::select(STATUS, "Status", choices);
    let form = Form::new(vec![
        Field::new(NAME, "Name", ""),
        if mixed { status.mixed() } else { status },
        Field::textarea(NOTES, "Notes", "", 3),
    ])
    .unwrap()
    .with_submit(Button::new(SAVE, "save", 's').unwrap().focus_on_shortcut())
    .unwrap();
    FormSession::new(form, SAVE, 's').unwrap()
}

fn send(session: &mut FormSession, key: KeyCode) -> Option<Action> {
    let modifiers = if key == KeyCode::BackTab {
        KeyModifiers::SHIFT
    } else {
        KeyModifiers::NONE
    };
    session.key(KeyEvent::new(key, modifiers), Instant::now())
}

#[test]
fn tab_preserves_insert_across_select_text_area_and_submit_in_both_directions() {
    use KeyCode::*;
    let mut form = session(false);
    form.open_new();
    for (key, control, mode) in [
        (Char('j'), NAME, Mode::Insert),
        (Tab, STATUS, Mode::Insert),
        (Char('j'), STATUS, Mode::Insert),
        (BackTab, NAME, Mode::Insert),
        (BackTab, SAVE, Mode::Insert),
        (Char('s'), SAVE, Mode::Insert),
        (Char('i'), SAVE, Mode::Insert),
        (BackTab, NOTES, Mode::Insert),
        (Enter, NOTES, Mode::Insert),
        (Tab, SAVE, Mode::Insert),
        (Tab, NAME, Mode::Insert),
        (Enter, NAME, Mode::Normal),
        (BackTab, SAVE, Mode::Normal),
        (Char('i'), SAVE, Mode::Normal),
        (Tab, NAME, Mode::Normal),
        (Tab, STATUS, Mode::Normal),
        (BackTab, NAME, Mode::Normal),
    ] {
        assert_eq!(send(&mut form, key), None, "{key:?}");
        let context = form.focus.context();
        assert_eq!((context.pane, context.mode), (control, mode), "{key:?}");
    }
    assert_eq!(form.form.value(NAME), Some("j"));
    assert_eq!(form.form.value(STATUS), Some("2"));
    assert_eq!(form.form.value(NOTES), Some("\n"));
    assert_eq!(send(&mut form, Char('s')), None);
    assert!(form.focus.is_focused(SAVE));
    assert_eq!(send(&mut form, Char('s')), None);
    assert_eq!(send(&mut form, Enter), Some(SUBMIT));
}

#[test]
fn tab_accepts_the_preview_escape_cancels_and_enter_finishes_in_place() {
    let mut form = session(false);
    form.open();
    assert_eq!(form.mode(), Mode::Normal);
    let action =
        |form: &mut FormSession, action| form.event(Event::Action(action, 1), Instant::now());
    action(&mut form, Action::NextField);
    action(&mut form, Action::Accept);
    send(&mut form, KeyCode::Down);
    assert_eq!(form.form.value(STATUS), Some("1"));
    assert!(
        form.status_line(Theme::new(false))
            .to_string()
            .contains("current One → Two")
    );
    action(&mut form, Action::Escape);
    assert_eq!(form.form.value(STATUS), Some("1"));
    assert_eq!(form.mode(), Mode::Normal);
    action(&mut form, Action::Insert);
    send(&mut form, KeyCode::Down);
    action(&mut form, Action::Accept);
    assert_eq!(form.form.value(STATUS), Some("2"));
    assert!(form.focus.is_focused(STATUS));
    assert_eq!(form.mode(), Mode::Normal);
    action(&mut form, Action::Insert);
    send(&mut form, KeyCode::Up);
    action(&mut form, Action::FocusNext);
    assert_eq!(form.form.value(STATUS), Some("1"));
    action(&mut form, Action::FocusNext);
    assert!(form.focus.is_focused(SAVE));
    assert_eq!(form.mode(), Mode::Insert);
    action(&mut form, Action::Escape);
    assert_eq!(form.mode(), Mode::Normal);
    action(&mut form, Action::FocusNext);
    action(&mut form, Action::Insert);
    action(&mut form, Action::FocusPrevious);
    assert_eq!(action(&mut form, Action::Accept), Outcome::Message(SUBMIT));
}

#[test]
fn traversal_keeps_mixed_values_distinct_from_an_explicit_empty_option() {
    use KeyCode::*;
    let mut form = session(true);
    form.open_new();
    send(&mut form, Tab);
    assert!(
        form.status_line(Theme::new(false))
            .to_string()
            .contains("Leave unchanged")
    );
    send(&mut form, Tab);
    assert!(
        form.prepare_submission(SubmissionMode::Changes)
            .unwrap()
            .is_empty()
    );
    send(&mut form, BackTab);
    send(&mut form, Down);
    send(&mut form, Tab);
    assert_eq!(form.form.changes().collect::<Vec<_>>(), [(STATUS, "")]);
    assert!(form.form.reset_field(STATUS));
    send(&mut form, BackTab);
    send(&mut form, End);
    send(&mut form, Enter);
    assert_eq!(form.form.changes().collect::<Vec<_>>(), [(STATUS, "2")]);
}

#[test]
fn focus_and_insert_use_the_same_field_surface() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut session = session(false);
    for color in [true, false] {
        let theme = Theme::builtin(crate::theme::BuiltinTheme::Lavender, color);
        let mut term = Terminal::new(TestBackend::new(42, 21)).unwrap();
        let mut render = |form: &mut FormSession| {
            term.draw(|frame| form.render(frame, frame.area(), true, theme))
                .unwrap();
            let buf = term.backend().buffer();
            let heading = (0..42).map(|x| buf[(x, 0)].symbol()).collect::<String>();
            (heading, buf[(2, 1)].bg, buf[(0, 1)].clone())
        };
        let (normal, surface, _) = render(&mut session);
        assert!(normal.contains("i to type"));
        send(&mut session, KeyCode::Char('i'));
        let (editing, background, border) = render(&mut session);
        assert!(editing.contains("INSERT"));
        assert_eq!(surface, background);
        assert_eq!(border.symbol(), "┃");
        if color {
            assert_eq!(Some(border.fg), theme.style(Role::Positive).fg);
        }
        send(&mut session, KeyCode::Esc);
    }
}

#[cfg(feature = "kitty")]
#[test]
fn submit_keeps_its_text_and_hit_box_and_reuses_kitty_placements() {
    use crate::{
        graphics::{FrameImages, Renderer},
        theme::BuiltinTheme,
    };
    use ratatui::{Terminal, backend::TestBackend};
    for (height, strips) in [(7, 2), (20, 4)] {
        let mut session = session(false);
        let mut term = Terminal::new(TestBackend::new(40, height)).unwrap();
        let mut renderer = Renderer::default();
        let mut draw = |graphics| {
            let requests = FrameImages::begin(graphics);
            let theme = Theme::builtin(BuiltinTheme::Lavender, true);
            term.draw(|frame| session.render(frame, frame.area(), true, theme))
                .unwrap();
            let buf = term.backend().buffer();
            let (_, area) = session.focus.areas().find(|(id, _)| *id == SAVE).unwrap();
            let middle = area.y + area.height / 2;
            if area.height == 3 {
                for y in [area.top(), area.bottom() - 1] {
                    assert_eq!(Some(buf[(area.x, y)].bg), theme.base_style().bg);
                }
            }
            let text = (area.x..area.right())
                .map(|x| buf[(x, middle)].symbol())
                .collect::<String>();
            assert!(text.contains("save"));
            let mut commands = Vec::new();
            renderer.present(&mut commands, requests, buf).unwrap();
            (area, String::from_utf8(commands).unwrap())
        };
        let (area, plain) = draw(false);
        assert!(plain.is_empty());
        let (graphic, output) = draw(true);
        assert_eq!(area, graphic);
        assert_eq!(output.matches("a=p,").count(), strips);
        assert!(draw(true).1.is_empty());
        assert!(draw(false).1.contains("a=d"));
    }
}
