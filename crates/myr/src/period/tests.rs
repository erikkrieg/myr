use super::*;
use crossterm::event::MouseButton;
use ratatui::{Terminal, backend::TestBackend, layout::Position};
fn picker() -> PeriodPicker {
    PeriodPicker::new(
        myr_period::resolve("2026", context()).unwrap(),
        context(),
        calendar_presets(),
    )
}
fn context() -> Context {
    Context::new(myr_period::date("2026-09-18").unwrap())
}
fn key(p: &mut PeriodPicker, code: KeyCode) -> Outcome {
    p.key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn expression(p: &mut PeriodPicker, text: &str) {
    p.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    p.paste(text);
}
#[test]
fn expression_preview_errors_cancellation_and_apply_are_separate() {
    let mut p = picker();
    expression(&mut p, "Nov - Feb");
    assert!(p.preview().unwrap_err().contains("Start is after end"));
    assert_eq!(key(&mut p, KeyCode::Enter), Outcome::Pending);
    expression(&mut p, "Jun 25 - Nov 25");
    assert_eq!(p.preview().unwrap().label(), "2026-06-25 → 2026-11-25");
    assert_eq!(
        key(&mut p, KeyCode::Enter),
        Outcome::Apply {
            range: p.preview().unwrap(),
            close: true
        }
    );
    assert_eq!(key(&mut p, KeyCode::Esc), Outcome::Pending);
    assert_eq!(key(&mut p, KeyCode::Esc), Outcome::Cancel);
}
#[test]
fn preset_preview_cancel_and_commit_keep_expression_and_range_consistent() {
    let mut p = picker();
    p.key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL));
    assert_eq!(p.preview().unwrap().label(), "2026-09-01 → 2026-09-30");
    key(&mut p, KeyCode::Char('j'));
    assert_eq!(p.preview().unwrap().label(), "2026-08-01 → 2026-08-31");
    key(&mut p, KeyCode::Esc);
    assert_eq!(p.preview().unwrap().label(), "2026-01-01 → 2026-12-31");
    key(&mut p, KeyCode::Enter);
    key(&mut p, KeyCode::Char('j'));
    assert_eq!(key(&mut p, KeyCode::Enter), Outcome::Pending);
    assert_eq!(p.form.form.value(EXPRESSION), Some("Last month"));
    assert_eq!(
        key(&mut p, KeyCode::Char('a')),
        Outcome::Apply {
            range: p.preview().unwrap(),
            close: true
        }
    );
    key(&mut p, KeyCode::Char('k'));
    key(&mut p, KeyCode::Char('i'));
    expression(&mut p, "2026");
    key(&mut p, KeyCode::Home);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Right);
    key(&mut p, KeyCode::Delete);
    key(&mut p, KeyCode::Char('4'));
    assert_eq!(p.preview().unwrap().label(), "2024-01-01 → 2024-12-31");
    assert_eq!(p.form.form.value(PRESET), Some(""));
}
#[test]
fn compact_select_mouse_and_keyboard_apply_use_the_same_range() {
    for (width, color) in [(80, true), (120, true), (80, false)] {
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        let mut p = picker();
        let render = |t: &mut Terminal<TestBackend>, p: &mut PeriodPicker| {
            t.draw(|f| {
                p.render(
                    f,
                    crate::pane::Placement::Center {
                        width: 64,
                        height: 16,
                    }
                    .area(f.area()),
                    Theme::new(color),
                )
            })
            .unwrap();
        };
        let mouse = |pos: Position| MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: pos.x,
            row: pos.y,
            modifiers: KeyModifiers::NONE,
        };
        render(&mut terminal, &mut p);
        let pos = (0..24)
            .flat_map(|y| (0..width).map(move |x| Position::new(x, y)))
            .find(|pos| p.form.focus.target_at(*pos) == Some(PRESET))
            .unwrap();
        p.mouse(mouse(pos));
        render(&mut terminal, &mut p);
        let buffer = terminal.backend().buffer();
        let pos = (0..24)
            .find_map(|y| {
                let line: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
                line.find("Last month").map(|x| Position::new(x as u16, y))
            })
            .unwrap();
        assert_eq!(p.mouse(mouse(pos)), Outcome::Pending);
        assert_eq!(p.preview().unwrap().label(), "2026-08-01 → 2026-08-31");
        render(&mut terminal, &mut p);
        let pos = (0..24)
            .flat_map(|y| (0..width).map(move |x| Position::new(x, y)))
            .find(|pos| p.form.focus.target_at(*pos) == Some(APPLY))
            .unwrap();
        assert_eq!(
            p.mouse(mouse(pos)),
            Outcome::Apply {
                range: p.preview().unwrap(),
                close: true
            }
        );
    }
}
#[test]
fn cancelling_help_filter_restores_query_and_viewport() {
    let mut p = picker();
    key(&mut p, KeyCode::Esc);
    key(&mut p, KeyCode::Char('?'));
    let help = p.help.as_mut().unwrap();
    help.restore_offset(3);
    key(&mut p, KeyCode::Char('/'));
    p.paste("preset");
    assert_eq!(p.help.as_ref().unwrap().query(), "preset");
    key(&mut p, KeyCode::Esc);
    let help = p.help.as_ref().unwrap();
    assert_eq!(help.query(), "");
    assert_eq!(help.offset(), 3);
    key(&mut p, KeyCode::Char('/'));
    p.paste("preset");
    key(&mut p, KeyCode::Enter);
    assert_eq!(p.help.as_ref().unwrap().query(), "preset");
    assert!(p.help_filter.is_none());
}

#[test]
fn opening_selects_the_first_preset_with_equal_bounds_without_rewriting_the_range() {
    for (expression, selected) in [
        ("2026-08-01 ... 2026-08-31", Some("Last month")),
        ("ytd", Some("Year to date")),
        ("all", Some("All history")),
        (">= Aug 2026", None),
        ("Aug 2 - Aug 31", None),
    ] {
        let range = myr_period::resolve(expression, context()).unwrap();
        let mut choices = calendar_presets();
        choices.insert(
            0,
            Preset {
                name: "Invalid".into(),
                expression: "bad date".into(),
            },
        );
        choices.push(Preset {
            name: "Duplicate last month".into(),
            expression: "Aug 2026".into(),
        });
        let p = PeriodPicker::new(range, context(), choices.clone());
        let index = p.form.form.value(PRESET).unwrap().parse::<usize>().ok();
        assert_eq!(
            index.map(|i| choices[i].name.as_str()),
            selected,
            "{expression}"
        );
        assert_eq!(
            p.form.form.value(EXPRESSION),
            Some(range.expression().as_str())
        );
        assert_eq!(p.preview(), Ok(range));
    }
    let range = myr_period::resolve("all", context()).unwrap();
    assert!(
        PeriodPicker::new(range, context(), vec![])
            .form
            .form
            .value(PRESET)
            .is_none()
    );
}
#[test]
fn form_commands_apply_with_explicit_close_intent_and_reject_invalid_drafts() {
    let command = |p: &mut PeriodPicker, text: &str| {
        key(p, KeyCode::Char(':'));
        assert_eq!(p.mode(), Mode::Command);
        p.paste(text);
        key(p, KeyCode::Enter)
    };
    let mut p = picker();
    expression(&mut p, "Aug 2026");
    key(&mut p, KeyCode::Esc);
    let range = p.preview().unwrap();
    assert_eq!(
        command(&mut p, "w"),
        Outcome::Apply {
            range,
            close: false
        }
    );
    assert_eq!(p.mode(), Mode::Normal);
    assert_eq!(command(&mut p, "wq"), Outcome::Apply { range, close: true });
    key(&mut p, KeyCode::Char('i'));
    expression(&mut p, "Nov - Feb");
    key(&mut p, KeyCode::Esc);
    assert_eq!(command(&mut p, "wq"), Outcome::Pending);
    assert!(p.preview().is_err());
    key(&mut p, KeyCode::Char(':'));
    key(&mut p, KeyCode::Esc);
    assert_eq!(p.mode(), Mode::Normal);
    assert_eq!(key(&mut p, KeyCode::Esc), Outcome::Cancel);
}

#[test]
fn shared_dispatch_preserves_period_preview_commands_and_cancel() {
    use crate::{
        Widget,
        focus::{Focus, Kind, Target},
        interaction::{InputDispatcher, InputResult},
        keys::Keymap,
        pane::PaneHost,
        widget::Event,
    };
    let id = PaneId("period");
    let mut p = picker();
    let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let mut focus = Focus::new(vec![Target::new(id, Kind::Input)], id).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut send = |p: &mut PeriodPicker, event| {
        input
            .event(&mut host, &mut focus, p, event, Instant::now())
            .unwrap()
    };
    let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    let ctrl = |c| Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    send(&mut p, ctrl('u'));
    send(&mut p, Event::Paste("not a date".into()));
    assert_eq!(send(&mut p, key(KeyCode::Enter)), InputResult::Handled);
    assert!(p.preview().is_err());
    send(&mut p, ctrl('u'));
    send(&mut p, Event::Paste("Aug 2026".into()));
    let august = myr_period::resolve("Aug 2026", context()).unwrap();
    assert_eq!(
        send(&mut p, key(KeyCode::Enter)),
        InputResult::Message(Outcome::Apply {
            range: august,
            close: true
        })
    );
    send(&mut p, key(KeyCode::Esc));
    assert!(p.commands().iter().any(|c| c.name == "wq"));
    send(&mut p, key(KeyCode::Char(':')));
    send(&mut p, Event::Paste("w".into()));
    assert_eq!(
        send(&mut p, key(KeyCode::Enter)),
        InputResult::Message(Outcome::Apply {
            range: august,
            close: false
        })
    );
    send(&mut p, ctrl('j'));
    send(&mut p, key(KeyCode::Char('j')));
    assert_eq!(p.preview().unwrap(), august);
    send(&mut p, key(KeyCode::Enter));
    send(&mut p, key(KeyCode::Char(':')));
    send(&mut p, Event::Paste("wq".into()));
    assert_eq!(
        send(&mut p, key(KeyCode::Enter)),
        InputResult::Message(Outcome::Apply {
            range: august,
            close: true
        })
    );
    send(&mut p, key(KeyCode::Char('?')));
    send(&mut p, key(KeyCode::Char('/')));
    send(&mut p, Event::Paste("preset".into()));
    assert_eq!(p.help.as_ref().unwrap().query(), "preset");
    send(&mut p, key(KeyCode::Esc));
    assert_eq!(p.help.as_ref().unwrap().query(), "");
    send(&mut p, key(KeyCode::Esc));
    assert_eq!(
        send(&mut p, key(KeyCode::Esc)),
        InputResult::Message(Outcome::Cancel)
    );
}
