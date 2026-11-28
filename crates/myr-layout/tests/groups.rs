use myr_layout::*;

fn catalog() -> PaneCatalog {
    PaneCatalog::new(
        ["a", "b", "c"]
            .map(|name| PaneSpec {
                name: name.to_owned().into(),
                minimum: Size::new(4, 3),
                widget: Options::default(),
                defaults: PanePatch::default(),
            })
            .to_vec(),
    )
    .unwrap()
}
fn leaf(name: &str) -> LayoutSpec {
    LayoutSpec::new(GridSpec::rows(&[&[name]]))
}
fn grouped(name: &str, child: LayoutSpec) -> GridSpec {
    GridSpec::rows(&[&[name]]).with_group(GroupSpec::new(name, child))
}
#[test]
fn explicit_groups_keep_depth_first_leaf_membership_across_variants() {
    let mut child = leaf("b");
    child.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 30).into(),
        GridSpec::rows(&[&["c", "b"]]).into(),
    ));
    let spec = LayoutSpec::new(
        GridSpec::rows(&[&["a", "work", "work"]]).with_group(GroupSpec::new("work", child)),
    );
    let layout = Layout::validate(&spec, &catalog()).unwrap();
    assert_eq!(
        layout
            .panes()
            .iter()
            .map(|p| p.value.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    let nodes: Vec<_> = layout.default_grid().nodes().collect();
    assert!(matches!(nodes[0], GridNode::Pane(p) if p.pane == "a"));
    assert!(matches!(nodes[1], GridNode::Group(g) if g.name.value == "work" && g.width == 2));
    assert_eq!(layout.default_grid().regions().len(), 1);
}
#[test]
fn repeated_leaf_in_siblings_is_rejected_but_local_alternatives_can_reuse_it() {
    let mut child = leaf("a");
    child.variants.push((
        Condition::Compare(Dimension::Rows, Comparison::Less, 10).into(),
        GridSpec::rows(&[&["a"]]).into(),
    ));
    Layout::validate(&LayoutSpec::new(grouped("work", child.clone())), &catalog()).unwrap();
    let spec = LayoutSpec::new(
        GridSpec::rows(&[&["work", "side"]])
            .with_group(GroupSpec::new("work", child))
            .with_group(GroupSpec::new("side", leaf("a"))),
    );
    assert!(
        Layout::validate(&spec, &catalog())
            .unwrap_err()
            .message
            .contains("multiple sibling regions")
    );
}
#[test]
fn invalid_groups_and_spans_fail_before_binding() {
    let invalid = [
        grouped("a", leaf("b")),
        GridSpec::rows(&[&["a"]]).with_group(GroupSpec::new("work", leaf("b"))),
        grouped("work", leaf("a")).with_group(GroupSpec::new("work", leaf("b"))),
        GridSpec::rows(&[&["work", "b"], &["c", "work"]])
            .with_group(GroupSpec::new("work", leaf("a"))),
        grouped(
            "work",
            LayoutSpec::new(GridSpec::rows(&[&["a"]]).with_rows(&[Track::Flex(0)])),
        ),
    ];
    for grid in invalid {
        assert!(Layout::validate(&LayoutSpec::new(grid), &catalog()).is_err());
    }
    let mut unknown = leaf("missing");
    unknown.default.value.cells[0][0].source = Source::rust("leaf origin");
    let mut group = GroupSpec::new("work", unknown);
    group.name.source = Source::rust("group origin");
    let error = Layout::validate(
        &LayoutSpec::new(GridSpec::rows(&[&["work"]]).with_group(group)),
        &catalog(),
    )
    .unwrap_err();
    assert!(error.message.starts_with("work:"));
    assert_eq!(error.source.name, "leaf origin");
    assert_eq!(error.related[0].name, "group origin");
}
#[test]
fn validation_bounds_depth_nodes_and_total_cells() {
    let mut spec = leaf("a");
    for _ in 0..MAX_LAYOUT_DEPTH {
        spec = LayoutSpec::new(grouped("work", spec));
    }
    Layout::validate(&spec, &catalog()).unwrap();
    spec = LayoutSpec::new(grouped("work", spec));
    assert!(
        Layout::validate(&spec, &catalog())
            .unwrap_err()
            .message
            .contains("16 groups")
    );
    let mut spec = leaf("a");
    spec.variants = (0..MAX_LAYOUT_NODES)
        .map(|_| {
            (
                Condition::Compare(Dimension::Cols, Comparison::Less, 1).into(),
                GridSpec::rows(&[&["a"]]).into(),
            )
        })
        .collect();
    assert!(
        Layout::validate(&spec, &catalog())
            .unwrap_err()
            .message
            .contains("4096 nodes")
    );
    let mut grid = GridSpec::rows(&[&["a"]]);
    grid.cells = vec![vec!["a".to_owned().into(); 32769]; 2];
    assert!(
        Layout::validate(&LayoutSpec::new(grid), &catalog())
            .unwrap_err()
            .message
            .contains("65536 cells")
    );
}
#[test]
fn nested_membership_is_disjoint_from_optional_floats() {
    let mut spec = ScreenSpec::new("home", LayoutSpec::new(grouped("work", leaf("a"))));
    spec.settings.floating = Some(vec![Located::from("a".to_owned())].into());
    let error = resolve(&catalog(), &[spec], &Overrides::default()).unwrap_err();
    assert!(error.message.contains("both grid and floating"));
}
