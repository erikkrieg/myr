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

fn draw_form(
    session: &mut FormSession,
    width: u16,
    height: u16,
    hint: &str,
    error: Option<&str>,
) -> String {
    let area = Rect::new(2, 1, width, height);
    let mut surface = crate::render::Surface::new(width + 4, height + 2);
    surface.draw(|frame| {
        let view = crate::widget::View {
            area,
            outer: frame.area(),
            bordered: true,
            focused: true,
            theme: Theme::new(false),
        };
        session.render_with_feedback(frame, view, hint, error);
    });
    for (id, hit) in session.focus.areas() {
        assert_eq!(hit.intersection(area), hit);
        assert_eq!(
            session.focus.target_at(Position::new(hit.x, hit.y)),
            Some(id)
        );
    }
    surface.text()
}

fn settings() -> FormSession {
    let number = Field::new(NAME, "Count", "12").on_adjust(|value, step| {
        let n = value.parse::<u32>().ok()?;
        Some(n.saturating_add_signed(step.delta()).min(19).to_string())
    });
    let form = Form::new(vec![number, Field::new(NOTES, "Notes", "ok")])
        .unwrap()
        .with_submit(Button::new(SAVE, "save", 's').unwrap().focus_on_shortcut())
        .unwrap()
        .with_cancel(PaneId("cancel"))
        .unwrap();
    FormSession::new(form, SAVE, 's').unwrap()
}

#[test]
fn stepping_is_local_to_the_normal_field_and_uses_the_current_draft() {
    use KeyCode::*;
    let mut session = settings();
    for (key, value) in [
        (Char('h'), "11"),
        (Right, "12"),
        (Char('l'), "13"),
        (Left, "12"),
    ] {
        assert_eq!(send(&mut session, key), None);
        assert_eq!(session.form.value(NAME), Some(value));
    }
    assert!(!session.is_dirty());
    session.action(Action::Right, 20);
    assert_eq!(session.form.value(NAME), Some("19"));
    assert_eq!(session.form.original_value(NAME), Some("12"));
    assert!(session.is_dirty());
    send(&mut session, Enter);
    send(&mut session, Tab);
    send(&mut session, BackTab);
    assert_eq!(session.form.value(NAME), Some("19"));
    send(&mut session, Char('h'));
    send(&mut session, Char('l'));
    send(&mut session, Enter);
    send(&mut session, Right);
    assert_eq!(session.form.value(NAME), Some("hl"));
    send(&mut session, Char('i'));
    session.paste("15");
    send(&mut session, Esc);
    send(&mut session, Char('i'));
    send(&mut session, Left);
    send(&mut session, Char('3'));
    send(&mut session, Esc);
    assert_eq!(session.form.value(NAME), Some("135"));
    session.action(RESET_FIELD, 1);
    assert!(!session.is_dirty());
    send(&mut session, Char('j'));
    assert_eq!(session.action(Action::Left, 1), Outcome::Ignored);
    assert_eq!(send(&mut session, Char('h')), Some(Action::Parent));
    send(&mut session, Char('l'));
    assert_eq!(session.mode(), Mode::Insert);
    session.paste("!");
    assert_eq!(session.form.value(NOTES), Some("ok!"));
}

#[test]
fn adjusting_a_select_respects_choices_custom_activation_and_mixed_values() {
    let select = SelectInput::new(
        vec![
            SelectOption::new("a", "Alpha"),
            SelectOption::new("b", "Beta"),
        ],
        "a",
    )
    .unwrap();
    let field = Field::select(STATUS, "Option", select)
        .mixed()
        .on_adjust(|_, step| Some(if step == Step::Next { "b" } else { "missing" }.into()))
        .on_activate("detail", "Inspect");
    let form = Form::new(vec![field])
        .unwrap()
        .with_submit(Button::new(SAVE, "save", 's').unwrap())
        .unwrap();
    let mut session = FormSession::new(form, SAVE, 's').unwrap();
    send(&mut session, KeyCode::Left);
    assert!(!session.is_dirty());
    assert_eq!(session.form.value(STATUS), None);
    send(&mut session, KeyCode::Char('l'));
    assert_eq!(session.form.value(STATUS), Some("b"));
    assert!(draw_form(&mut session, 34, 6, "", None).contains("‹ Beta ›"));
    assert_eq!(
        send(&mut session, KeyCode::Enter),
        Some(Action::Custom("detail"))
    );
    send(&mut session, KeyCode::Char('i'));
    send(&mut session, KeyCode::Up);
    send(&mut session, KeyCode::Esc);
    assert_eq!(session.form.value(STATUS), Some("b"));
}

#[test]
fn step_and_cancel_hits_follow_the_visible_controls() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let click = |session: &mut FormSession, x, y| {
        session.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        })
    };
    let mut session = settings();
    assert_eq!(session.form.height(), 7);
    let text = draw_form(&mut session, 38, 7, "", None);
    assert!(
        text.contains("‹ 12 ›") && text.contains("cancel") && text.contains("Esc"),
        "{text}"
    );
    let arrows = session.form.arrows.as_ref().unwrap();
    let left = arrows.left;
    let right = arrows.right;
    assert_eq!(click(&mut session, right.right() - 1, right.y), None);
    assert_eq!(session.form.value(NAME), Some("13"));
    assert_eq!(click(&mut session, left.x, left.y), None);
    assert!(!session.is_dirty());
    let cancel = PaneId("cancel");
    let rect = session
        .focus
        .areas()
        .find(|(id, _)| *id == cancel)
        .unwrap()
        .1;
    assert_eq!(click(&mut session, rect.x, rect.y), Some(Action::Escape));
    assert!(draw_form(&mut session, 10, 1, "", None).contains("Esc"));
    assert_eq!(send(&mut session, KeyCode::Enter), Some(Action::Escape));
    send(&mut session, KeyCode::Tab);
    assert!(draw_form(&mut session, 4, 1, "", None).contains("12"));
    assert!(session.form.arrows.is_none());
    assert_eq!(click(&mut session, rect.x, rect.y), None);
    send(&mut session, KeyCode::Char('i'));
    send(&mut session, KeyCode::BackTab);
    assert_eq!(session.mode(), Mode::Insert);
    assert_eq!(send(&mut session, KeyCode::Esc), None);
    assert_eq!(send(&mut session, KeyCode::Esc), Some(Action::Escape));
    send(&mut session, KeyCode::Char('s'));
    assert_eq!(send(&mut session, KeyCode::Enter), Some(SUBMIT));
}

#[test]
fn short_forms_follow_the_active_value_through_tabs_errors_and_resize() {
    use KeyCode::*;
    let mut form = session(false);
    form.open_new();
    form.paste("Vega");
    for (key, value) in [
        (Home, "Vega"),
        (Tab, "One"),
        (Down, "Two"),
        (Tab, "last line"),
        (Tab, "save"),
    ] {
        send(&mut form, key);
        if form.focus.is_focused(NOTES) {
            form.paste("first line\nlast line");
        }
        for height in 0..=16 {
            for error in [None, Some("Please check the selected value. ".repeat(5))] {
                let screen = draw_form(&mut form, 36, height, "Helpful hint", error.as_deref());
                if height == 0 {
                    assert_eq!(form.focus.areas().count(), 0);
                    continue;
                }
                assert!(screen.contains(value), "{height} rows: {screen}");
                assert_eq!(form.mode(), Mode::Insert);
                let room_for_both = height >= 2 + u16::from(error.is_some());
                assert_eq!(
                    screen.contains("save"),
                    room_for_both || form.focus.is_focused(SAVE)
                );
                if height == 1 {
                    assert_eq!(form.focus.areas().count(), 1);
                }
                if error.is_some() && height > 1 {
                    assert!(screen.contains("Please check"));
                }
            }
        }
    }
    let screen = draw_form(&mut form, 36, 16, "Helpful hint", None);
    for text in ["Vega", "Two", "last line", "save", "Helpful hint"] {
        assert!(screen.contains(text), "{screen}");
    }
}

#[test]
fn growing_the_form_fills_space_above_the_last_field() {
    let mut form = session(false);
    form.focus.focus(NOTES);
    let short = draw_form(&mut form, 36, 4, "", None);
    assert!(
        short.contains("Notes") && !short.contains("Status"),
        "{short}"
    );

    for error in [None, Some("Check the notes"), None] {
        let taller = draw_form(&mut form, 36, 9, "", error);
        assert!(
            taller.contains("Notes") && !taller.contains("Name"),
            "{taller}"
        );
        assert_eq!(taller.contains("Status"), error.is_none(), "{taller}");
        assert!(form.focus.is_focused(NOTES));
    }
}

#[test]
fn compact_submit_and_optional_hint_leave_room_for_all_fields() {
    let mut form = session(false);
    let fields = form.form.height() - 3;
    for height in fields + 1..=fields + 4 {
        let screen = draw_form(&mut form, 36, height, "A hint", None);
        assert!(screen.contains("Name") && screen.contains("Status") && screen.contains("Notes"));
        assert_eq!(screen.contains("A hint"), height >= fields + 2);
        let (_, button) = form.focus.areas().find(|(id, _)| *id == SAVE).unwrap();
        assert_eq!(button.height, if height == fields + 4 { 3 } else { 1 });
    }
}

#[test]
fn one_row_without_a_pane_still_shows_the_input_and_then_submit() {
    let mut form = session(false);
    let mut surface = crate::render::Surface::new(32, 1);
    form.open_new();
    form.paste("Path");
    for (id, text) in [(NAME, "Path"), (SAVE, "save")] {
        surface.draw(|frame| form.render(frame, frame.area(), true, Theme::new(false)));
        assert!(surface.text().contains(text));
        assert_eq!(form.focus.target_at(Position::new(1, 0)), Some(id));
        send(&mut form, KeyCode::BackTab);
    }
}

#[test]
fn reopening_for_input_returns_to_the_first_field_with_the_draft_intact() {
    let mut form = session(false);
    form.open_new();
    form.paste("doc");
    send(&mut form, KeyCode::BackTab);
    send(&mut form, KeyCode::Esc);
    assert!(form.focus.is_focused(SAVE));
    form.open_new();
    form.paste("ument");
    assert_eq!(form.mode(), Mode::Insert);
    assert_eq!(form.form.value(NAME), Some("document"));
}

#[test]
fn scrollbars_and_borders_leave_room_for_a_value_at_narrow_widths() {
    let mut form = session(false);
    form.open_new();
    form.paste("X");
    for width in 2..=12 {
        assert!(draw_form(&mut form, width, 4, "", None).contains('X'));
    }
    send(&mut form, KeyCode::Tab);
    send(&mut form, KeyCode::Down);
    for width in 1..=12 {
        assert!(draw_form(&mut form, width, 2, "", None).contains('T'));
    }
}
