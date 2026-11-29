use myr_language::{format, grids, parse, parse_recovering};
use myr_layout::*;

const SOURCE: &str = "pane records {title:'Records'}\npane details {title:'Details'}\npane summary {title:'Summary'}\npane activity {title:'Activity'}\nscreen home [\n {columns:['1fr',28],columnGap:2}\n work side\n // independent rows\n group /* name */ work [{rows:[8,'1fr'],rowGap:1} records\n details] rows < 13 [records]\n group side [summary\n activity] cols < 30 [summary]\n] cols < 50 [records]\n";
fn app(text: &str) -> Result<ApplicationDefinition, Error> {
    let doc = parse("groups.myr", text)?;
    let panes = PaneCatalog::new(
        doc.overrides
            .panes
            .keys()
            .map(|name| PaneSpec {
                name: name.clone().into(),
                minimum: Size::new(1, 1),
                widget: Default::default(),
                defaults: Default::default(),
            })
            .collect(),
    )?;
    ApplicationDefinition::from_declarations(&panes, &doc.overrides)
}
#[test]
fn nested_source_preserves_scopes_variants_sizing_and_locations() {
    let doc = parse("groups.myr", SOURCE).unwrap();
    let layout = doc.overrides.screens[0].layout.as_ref().unwrap();
    assert_eq!(grids(layout).len(), 6);
    let group = &layout.default.value.groups[0];
    assert_eq!(group.name.value, "work");
    assert_eq!(group.name.source.line, 9);
    assert_eq!(&SOURCE[group.name.source.bytes.clone()], "work");
    assert_eq!(group.layout.variants.len(), 1);
    assert_eq!(
        group
            .layout
            .default
            .value
            .sizing
            .as_ref()
            .unwrap()
            .value
            .row_gap
            .as_ref()
            .unwrap()
            .value,
        1
    );
    assert_eq!(
        &SOURCE[group.layout.default.value.cells[1][0].source.bytes.clone()],
        "details"
    );
    app(SOURCE).unwrap().resolve(&Overrides::default()).unwrap();
    let formatted = format("groups.myr", SOURCE).unwrap();
    assert!(formatted.contains("group /* name */ work [\n    {"));
    assert!(formatted.contains("\n    records\n    details\n  ] rows < 13 [\n    records\n  ]"));
    assert!(formatted.contains("// independent rows"));
    assert_eq!(format("groups.myr", &formatted).unwrap(), formatted);
    app(&formatted)
        .unwrap()
        .resolve(&Overrides::default())
        .unwrap();
}
#[test]
fn nested_validation_uses_the_shared_rules_and_source_path() {
    for (body, message) in [
        ("work group work [missing]", "Unknown pane"),
        ("a work group work [a]", "multiple sibling"),
        ("work group work [a] group work [b]", "Duplicate group"),
        ("a group work [b]", "not placed"),
        ("a group a [b]", "shadow"),
        ("work empty\nempty work group work [a]", "rectangle"),
        ("work group work [{columns:[1,2]} a]", "track"),
    ] {
        let text = format!("pane a {{title:'a'}} pane b {{title:'b'}} screen home [{body}]");
        let result = app(&text).and_then(|a| a.resolve(&Overrides::default()));
        let error = result.unwrap_err();
        assert!(
            error
                .message
                .to_lowercase()
                .contains(&message.to_lowercase()),
            "{body}: {error}"
        );
        assert_eq!(error.source.name, "groups.myr");
    }
    let doc = parse("groups.myr", "screen home [work group work [a] b]").unwrap_err();
    assert!(doc.message.contains("precede"));
}
#[test]
fn contextual_group_keyword_preserves_flat_names_and_quoted_group_names() {
    for text in [
        "pane group {title:'Group'} pane a {title:'A'} screen home [group a]",
        "pane a {title:'A'} screen home ['group' group 'group' [a]]",
        "pane a {title:'A'} screen home ['主 desk' group '主 desk' [a]]",
    ] {
        app(text).unwrap().resolve(&Overrides::default()).unwrap();
        assert_eq!(
            format("groups.myr", &format("groups.myr", text).unwrap()).unwrap(),
            format("groups.myr", text).unwrap()
        );
    }
}
#[test]
fn nested_depth_is_bounded_during_parse_and_recovery_keeps_later_declarations() {
    let mut grid = "[a]".to_owned();
    for _ in 0..MAX_LAYOUT_DEPTH {
        grid = format!("[work group work {grid}]");
    }
    parse("deep.myr", &format!("screen home {grid}")).unwrap();
    let invalid = format!("screen home [work group work {grid}]\npane later {{title:'Kept'}}");
    assert!(
        parse("deep.myr", &invalid)
            .unwrap_err()
            .message
            .contains("16")
    );
    let partial = parse_recovering(
        "partial.myr",
        "screen home [work group work [a\npane later {title:'Kept'}",
    );
    assert!(!partial.errors.is_empty());
    assert!(partial.document.overrides.panes.contains_key("later"));
}
