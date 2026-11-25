use myr::{
    json5::highlight,
    ratatui::style::{Color, Modifier},
    theme::Theme,
};

#[test]
fn json5_syntax_distinguishes_keys_values_comments_and_escapes() {
    let source = r#"{
  // retained comment
  unquoted /* before colon */ : 'value',
  "quoted": "https://example.test/a/*not a comment*/",
  escaped: 'it\'s fine',
  真: "é界", \u006b: null,
  flags: [true, false, null],
  numbers: [-12.5e+2, +.5, 1., 0xCA, +Infinity, -NaN],
  "42": "-42.04",
}"#;
    let lines = highlight(source, Theme::new(true));
    let spans: Vec<_> = lines.iter().flat_map(|l| &l.spans).collect();
    for (text, color) in [
        ("unquoted", Color::Cyan),
        ("\"quoted\"", Color::Cyan),
        ("真", Color::Cyan),
        (r"\u006b", Color::Cyan),
        ("\"42\"", Color::Cyan),
        ("'value'", Color::Green),
        (r"'it\'s fine'", Color::Green),
        ("\"https://example.test/a/*not a comment*/\"", Color::Green),
        ("\"é界\"", Color::Green),
        ("\"-42.04\"", Color::Green),
        ("true", Color::Magenta),
        ("false", Color::Magenta),
        ("null", Color::Magenta),
        ("-12.5e+2", Color::Yellow),
        ("+.5", Color::Yellow),
        ("1.", Color::Yellow),
        ("0xCA", Color::Yellow),
        ("+Infinity", Color::Yellow),
        ("-NaN", Color::Yellow),
    ] {
        let span = spans.iter().find(|s| s.content == text).expect(text);
        assert_eq!(span.style.fg, Some(color), "{text}");
    }
    for text in ["// retained comment", "/* before colon */", "{"] {
        let span = spans.iter().find(|s| s.content == text).expect(text);
        assert!(span.style.add_modifier.contains(Modifier::DIM), "{text}");
    }
}

#[test]
fn highlighting_preserves_source_including_incomplete_and_multiline_input() {
    for source in [
        "",
        "\n",
        "\r\n\t \n",
        "{}",
        "[",
        "/",
        "/*",
        "// comment",
        "{ broken: 'unfinished",
        "{ broken: 'escape\\",
        "😀",
        "\u{feff}{/*界\ncomment*/key:'continued\\\nvalue',}\n",
        "{\r\n\tkey: 'continued\\\r\nvalue',// fine\r\n}\r\n",
        r#"{"description":"A \"quoted\" name", "amount":"12.30", "valid":true}"#,
    ] {
        for color in [true, false] {
            let lines = highlight(source, Theme::new(color));
            assert_eq!(
                lines
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("\n"),
                source
            );
        }
    }
    let lines = highlight(
        "/* start\nend */\n{ key: 'first\\\nsecond' }",
        Theme::new(true),
    );
    assert!(lines[1].spans[0].style.add_modifier.contains(Modifier::DIM));
    assert_eq!(lines[3].spans[0].style.fg, Some(Color::Green));
}

#[test]
fn monochrome_has_no_syntax_colors_but_preserves_hierarchy() {
    let lines = highlight(
        "{key: 'value', enabled: true, count: 2} // note",
        Theme::new(false),
    );
    let spans = &lines[0].spans;
    assert!(
        spans
            .iter()
            .all(|s| s.style.fg.is_none() && s.style.bg.is_none())
    );
    for text in ["key", "enabled", "true"] {
        let span = spans.iter().find(|s| s.content == text).expect(text);
        assert!(span.style.add_modifier.contains(Modifier::BOLD));
    }
    assert!(
        spans
            .last()
            .unwrap()
            .style
            .add_modifier
            .contains(Modifier::DIM)
    );
}
