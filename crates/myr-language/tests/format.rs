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
fn sized_grid_formatting_preserves_json5_comments_and_variant_boundaries() {
    let input = "screen home [/* dimensions */{columns:[24,'1fr'],rows:[3,'1fr'], columnGap:2,/* gap\n   stays literal */rowGap:1} a a\nb empty] cols < 80 [{rows:[3,'1fr']} a\nb]";
    let formatted = format("sized.myr", input).unwrap();
    assert!(formatted.contains("columns: [\n      24,"));
    assert!(formatted.contains("/* dimensions */"));
    assert!(formatted.contains("/* gap\n   stays literal */"));
    assert!(formatted.contains("\n  a a\n  b empty\n]"));
    assert_eq!(format("sized.myr", &formatted).unwrap(), formatted);
}
