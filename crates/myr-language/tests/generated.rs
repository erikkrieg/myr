use myr_language::{
    format, parse, parse_recovering,
    syntax::{Kind, tokens},
};

#[test]
fn bounded_generated_json5_and_grids_round_trip_and_recover_at_unicode_boundaries() {
    for seed in 0..96 {
        let words = ["plain", "猫", "😀", "key.with/slash"];
        let word = words[seed % words.len()];
        let number = ["0x12", "-1.25", "Infinity", "NaN", "123456789012345678901"][seed % 5];
        let source = format!(
            "// seed {seed}\npane 'p{word}' {{custom:{{'nested/key':[true,{number},'/* literal */',],text:'value {word}'}},title:'A'}}\npane b {{title:'B'}}\nscreen home ['p{word}' b\n b 'p{word}'] cols < {} [b]\n",
            40 + seed
        );
        let formatted = format("generated.myr", &source).unwrap();
        assert_eq!(format("generated.myr", &formatted).unwrap(), formatted);
        let before = parse("generated.myr", &source).unwrap();
        let after = parse("generated.myr", &formatted).unwrap();
        let name = format!("p{word}");
        assert_eq!(
            before.overrides.panes[&name].value.widget.to_json5(),
            after.overrides.panes[&name].value.widget.to_json5()
        );
        let token_text = |s: &str| {
            tokens(s)
                .into_iter()
                .filter(|t| t.kind != Kind::Whitespace)
                .map(|t| t.text(s).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(token_text(&source), token_text(&formatted));
        let boundaries: Vec<_> = source.char_indices().map(|(i, _)| i).collect();
        for index in [
            1,
            boundaries.len() / 3,
            boundaries.len() / 2,
            boundaries.len() - 1,
        ] {
            let truncated = &source[..boundaries[index]];
            let edited = format!("{truncated}\npane recovered {{title:'End'}}");
            let result = parse_recovering("generated.myr", &edited);
            for error in result.errors {
                assert!(error.source.bytes.end <= edited.len());
                assert!(edited.is_char_boundary(error.source.bytes.start));
                assert!(edited.is_char_boundary(error.source.bytes.end));
            }
            assert_eq!(
                tokens(&edited)
                    .iter()
                    .map(|t| t.text(&edited))
                    .collect::<String>(),
                edited
            );
        }
    }
}
