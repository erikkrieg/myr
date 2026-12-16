use super::*;
use myr::input::TextArea;

fn word_backspaces() -> [KeyEvent; 4] {
    [
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::ALT),
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::CONTROL),
        KeyEvent::new(
            KeyCode::Char('h'),
            KeyModifiers::ALT | KeyModifiers::CONTROL,
        ),
        KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL),
    ]
}

#[test]
fn backspace_removes_a_flag_joined_by_the_previous_backspace() {
    let mut input = TextInput::new("🇺x🇸");
    input.edit(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
    input.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(input.value(), "🇺🇸");
    input.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(input.value(), "");
}

#[test]
fn deleting_a_line_break_keeps_the_cursor_after_the_joined_grapheme() {
    let mut area = TextArea::new("a\n\u{301}tail");
    area.edit(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
    area.edit(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
    assert_eq!(area.value(), "a\u{301}tail");
    area.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(area.value(), "tail");
}

#[test]
fn word_backspace_keeps_the_cursor_after_the_joined_grapheme() {
    for key in word_backspaces() {
        let mut area = TextArea::new("one two\n\u{301}tail");
        area.edit(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
        area.edit(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        assert!(area.edit(key));
        assert_eq!(area.value(), "one \u{301}tail");
        area.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(area.value(), "onetail");
    }
}

#[test]
fn word_backspace_preserves_suffix_and_graphemes_in_shared_inputs() {
    for key in word_backspaces() {
        for (prefix, expected) in [
            ("", ""),
            ("   ", ""),
            ("hello", ""),
            ("hello world  ", "hello "),
            ("hello\u{a0}world", "hello\u{a0}"),
            ("notes /tmp/file.csv", "notes "),
            ("界 cafe\u{301}", "界 "),
            ("café 👨‍👩‍👧‍👦", "café "),
        ] {
            let mut input = TextInput::new(format!("{prefix}TAIL"));
            for _ in 0..4 {
                input.edit(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
            }
            assert_eq!(input.edit(key), prefix != expected, "{prefix:?}, {key:?}");
            assert_eq!(input.value(), format!("{expected}TAIL"));
            input.insert("X");
            assert_eq!(input.value(), format!("{expected}XTAIL"));
        }

        let mut area = TextArea::new("");
        area.insert("first line\nsecond café 👨‍👩‍👧‍👦TAIL");
        for _ in 0..4 {
            area.edit(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        }
        assert!(area.edit(key));
        area.insert("X");
        assert_eq!(area.value(), "first line\nsecond café XTAIL");
    }
}

#[test]
fn word_backspace_reaches_all_text_modes_without_navigation() {
    let map = Keymap::new(Keymap::standard()).unwrap();
    for mode in [Mode::Insert, Mode::Filter, Mode::Command] {
        for key in word_backspaces() {
            assert_eq!(
                Keys::default().feed(&map, context(mode, Kind::Input), key, Instant::now()),
                Dispatch::Text(key)
            );
        }
    }
}
