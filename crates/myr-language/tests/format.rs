use myr_language::{editing, format, parse};
#[test]
fn preserves_comments_literals_and_responsive_grid_rows() {
    let input = "// heading\npane x {custom:{price:+0x2, list:['hello',/* keep */true,], value:Infinity, /* nested */ text:'a\\\nb',},title:'X'}\npane longer {title:'Long'}\nscreen home [x longer\nlonger x] cols > 40 [longer x]\n";
    let output = format("sample.myr", input).unwrap();
    assert_eq!(format("sample.myr", &output).unwrap(), output);
    assert!(output.contains("  custom: {\n    price: +0x2,"));
    assert!(output.contains("/* keep */"));
    assert!(output.contains("[\n  x      longer\n  longer x\n] cols > 40 [\n  longer x\n]"));
    assert!(output.contains("text: 'a\\\nb'"));
}
#[test]
fn comments_and_wide_quoted_grid_cells_remain_safe() {
    let input = "pane '猫' {title:'cat',}// inline\npane x {foo: [1,2]}\nscreen home [ // before\n '猫' x // row\n x '猫'\n /* after */ ]";
    let output = format("wide.myr", input).unwrap();
    assert_eq!(format("wide.myr", &output).unwrap(), output);
    assert!(output.contains("// inline"));
    assert!(format("invalid.myr", "pane x { broken:").is_err());
}

#[test]
fn repeated_cells_comments_and_variant_boundaries_stay_intact() {
    let input = "screen home [a a b\na a c] cols < 80 [/* narrow */ a\nb\nc]";
    let formatted = format("cells.myr", input).unwrap();
    assert!(formatted.contains("\n  a a b\n  a a c\n]"));
    assert!(formatted.contains("/* narrow */"));
    assert_eq!(format("cells.myr", &formatted).unwrap(), formatted);
}

#[test]
fn insert_option_separates_a_new_widget_setting_from_the_pane_title() {
    let document = parse("pane.myr", "pane p { title: 'A' }").unwrap();
    let widget = &document.overrides.panes["p"].value.widget;
    let edited = editing::insert_option(&document, widget, "enabled", "true").unwrap();
    assert_eq!(edited, "pane p { title: 'A', \n  enabled: true,\n}");
    parse("pane.myr", &edited).unwrap();
}

#[test]
fn missing_comma_follows_the_last_framework_field_in_a_screen_pane() {
    let input =
        "screen home {panes:{p:{data:[{x:1}],title:'猫',floating:{width:20,} /* , */}}} [p]";
    let document = parse("screen.myr", input).unwrap();
    let widget = &document.overrides.screens[0].settings.panes["p"].widget;
    let at = input.find(" /* , */").unwrap();
    assert_eq!(editing::missing_comma(&document, widget).unwrap(), Some(at));
    let edited = editing::insert_option(&document, widget, "enabled", "true").unwrap();
    assert_eq!(
        edited,
        "screen home {panes:{p:{data:[{x:1}],title:'猫',floating:{width:20,}, /* , */\n  enabled: true,\n}}} [p]"
    );
    parse("screen.myr", &edited).unwrap();
}

#[test]
fn empty_and_comma_terminated_panes_need_no_extra_separator() {
    for input in [
        "pane p {}",
        "pane p { /* , */ }",
        "pane p { data: [{x:1}], }",
        "pane p { title: 'A' /* keep */, // end\n}",
        "pane p { data: [1, 2], border: false, /* keep */ }",
    ] {
        let document = parse("pane.myr", input).unwrap();
        let pane = &document.overrides.panes["p"];
        let full = editing::options_after(&document, &pane.source)
            .unwrap()
            .unwrap();
        for object in [&pane.value.widget, &full] {
            assert_eq!(
                editing::missing_comma(&document, object).unwrap(),
                None,
                "{input}"
            );
            let edited = editing::insert_option(&document, object, "enabled", "true").unwrap();
            parse("pane.myr", &edited).unwrap();
        }
    }
}

#[test]
fn editing_rejects_spans_from_a_different_file() {
    let input = "pane p { data: 1 }";
    let document = parse("one.myr", input).unwrap();
    let foreign = parse("two.myr", input).unwrap();
    let pane = &foreign.overrides.panes["p"];
    let widget = &pane.value.widget;
    assert!(editing::options_after(&document, &pane.source).is_err());
    assert!(editing::missing_comma(&document, widget).is_err());
    assert!(editing::insert_option(&document, widget, "more", "2").is_err());
    assert!(editing::remove_option(&document, widget, "data").is_err());
}

#[test]
fn editing_rejects_invalid_or_unaligned_spans() {
    let input = "pane p { title: '猫' }";
    let document = parse("pane.myr", input).unwrap();
    let pane = &document.overrides.panes["p"];
    let mid_char = input.find('猫').unwrap() + 1;
    for span in [0..0, 0..mid_char, mid_char..input.len(), 0..usize::MAX] {
        let mut object = pane.value.widget.clone();
        object.source.bytes = span;
        assert!(editing::missing_comma(&document, &object).is_err());
        assert!(editing::insert_option(&document, &object, "data", "[]").is_err());
        assert!(editing::remove_option(&document, &object, "title").is_err());
    }
    let mut name = pane.source.clone();
    name.bytes.end = mid_char;
    assert!(editing::options_after(&document, &name).is_err());
}
