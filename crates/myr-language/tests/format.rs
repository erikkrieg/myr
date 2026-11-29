use myr_language::format;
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
