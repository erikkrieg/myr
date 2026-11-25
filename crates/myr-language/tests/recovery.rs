use myr_language::{parse, parse_recovering, syntax::tokens};
#[test]
fn unfinished_blocks_keep_unaffected_declarations_and_exact_ranges() {
    let text = "pane before {title:'😀'}\r\npane broken {value:\r\npane after {title:'After'}\r\nscreen home [before after]";
    let parsed = parse_recovering("draft.myr", text);
    assert!(parse("draft.myr", text).is_err());
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.document.overrides.panes.len(), 2);
    assert_eq!(parsed.document.overrides.screens.len(), 1);
    let after = &parsed.document.overrides.panes["after"].source;
    assert_eq!(after.line, 3);
    assert_eq!(&text[after.bytes.clone()], "after");
    assert_eq!(parsed.document.text, text);
    assert_eq!(
        tokens(text)
            .iter()
            .map(|t| t.text(text))
            .collect::<String>(),
        text
    );
}
#[test]
fn multiple_errors_do_not_turn_comments_or_strings_into_declarations() {
    let text = "pane first {title:'first'}\npane first {title:'duplicate'}\npane bad {value:\n/* pane fake {}\nscreen fake [first] */\npane quoted {value:'pane fake {}'}\npane last {title:'last'}";
    let parsed = parse_recovering("draft.myr", text);
    assert_eq!(parsed.errors.len(), 2);
    assert_eq!(parsed.document.overrides.panes.len(), 3);
    assert_eq!(
        parsed.document.overrides.panes["first"]
            .value
            .title
            .as_ref()
            .unwrap()
            .value,
        "first"
    );
    assert!(!parsed.document.overrides.panes.contains_key("fake"));
    let valid = "pane first {title:'first'}\nscreen home [first]";
    assert!(parse_recovering("draft.myr", valid).errors.is_empty());
}
