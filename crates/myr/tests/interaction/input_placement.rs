use super::*;
use myr::{
    input_area::{
        InputConfig, InputLine, InputPlacement, InputPresentation, InputScope, OverlayStyle,
    },
    pane::{Footer, Pane},
    ratatui::widgets::Paragraph,
};
use unicode_width::UnicodeWidthStr;

#[test]
fn input_policy_resolves_pane_screen_and_app_without_leaking_between_screens() {
    let border = InputPlacement::bottom_border();
    let inside = InputPlacement::reserved(InputScope::Pane);
    let floating = InputPlacement {
        scope: InputScope::Pane,
        presentation: InputPresentation::Overlay(OverlayStyle::Floating),
    };
    let screen_line = InputPlacement::reserved(InputScope::Screen);
    let config = InputConfig::new(border, [("inside", inside)]).with_panes([
        ("inside", TABLE, border),
        ("other", TABLE, floating),
        ("screen", TABLE, screen_line),
    ]);
    for (screen, pane, expected) in [
        ("default", TABLE, border),
        ("default", INPUT, border),
        ("inside", TABLE, border),
        ("inside", INPUT, inside),
        ("other", TABLE, floating),
        ("other", INPUT, border),
        ("screen", TABLE, screen_line),
    ] {
        assert_eq!(config.placement_for_pane(&screen, pane), expected);
        let screen_area = Rect::new(0, 0, 80, 30);
        let outer = Rect::new(2, 2, 40, 20);
        let content = Rect::new(4, 3, 36, 18);
        let mut regions = config.regions_for(&screen, screen_area);
        let available = regions.bordered_pane_content(&[pane], outer, content);
        let reserved = expected == inside;
        assert_eq!(available.height, content.height - u16::from(reserved));
        let bounds = regions.bounds(expected.scope, pane);
        assert_eq!(
            bounds.bottom(),
            match expected.scope {
                InputScope::Screen => screen_area.bottom(),
                InputScope::Pane if expected == border => outer.bottom(),
                InputScope::Pane => content.bottom(),
            }
        );
        assert_eq!(
            regions.screen_content().height,
            if screen == "screen" { 29 } else { 30 }
        );
    }
}

#[test]
fn border_inputs_preserve_footer_neighbors_and_corners_and_restore_the_border() {
    let theme = Theme::new(false);
    for outer in [
        Rect::new(2, 2, 72, 16),
        Rect::new(2, 2, 18, 8),
        Rect::new(2, 2, 3, 3),
        Rect::new(2, 2, 1, 1),
        Rect::default(),
    ] {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        for prefix in [": ", "/ "] {
            for value in [
                None,
                Some("long query that fills the line"),
                Some("d"),
                Some(""),
                Some("界e\u{301}"),
                None,
            ] {
                let mut bounds = Rect::default();
                let mut surface = Rect::default();
                let mut before = None;
                terminal
                    .draw(|frame| {
                        frame.render_widget(Paragraph::new("neighbor"), Rect::new(0, 22, 80, 1));
                        let mut regions = InputConfig::new(InputPlacement::bottom_border(), [])
                            .regions_for(&(), frame.area());
                        let inner = Pane::new("Example")
                            .focused(true)
                            .render(frame, outer, theme);
                        let content = regions.bordered_pane_content(&[TABLE], outer, inner);
                        assert_eq!(content, inner);
                        bounds = regions.bounds(InputScope::Pane, TABLE);
                        let body = Footer::new("footer").render(frame, content);
                        frame.render_widget(Paragraph::new("body\n".repeat(30)), body);
                        if outer.width > 20 {
                            frame.render_widget(
                                Paragraph::new("End"),
                                Rect::new(outer.right() - 6, outer.bottom() - 1, 3, 1),
                            );
                        }
                        before = Some(frame.buffer_mut().clone());
                        if let Some(value) = value {
                            surface = InputLine {
                                title: "",
                                prefix,
                                presentation: InputPresentation::BottomBorder,
                                active: true,
                            }
                            .render(
                                frame,
                                bounds,
                                &TextInput::new(value),
                                theme,
                            );
                        }
                    })
                    .unwrap();
                let buffer = terminal.backend().buffer();
                assert_eq!(buffer[(0, 22)].symbol(), "n");
                if let Some(value) = value {
                    assert_eq!(
                        usize::from(surface.width),
                        (prefix.width() + value.width() + 3).min(usize::from(bounds.width))
                    );
                }
                let before = before.unwrap();
                for y in 0..24 {
                    for x in 0..80 {
                        if !surface.contains(Position::new(x, y)) {
                            assert_eq!(buffer[(x, y)], before[(x, y)]);
                        }
                    }
                }
                if outer.width > 3 {
                    let y = outer.bottom() - 1;
                    assert_eq!(buffer[(outer.x, y)].symbol(), "└");
                    assert_eq!(buffer[(outer.right() - 1, y)].symbol(), "┘");
                    assert_eq!(buffer[(bounds.x, y - 1)].symbol(), "f");
                    assert_eq!(
                        buffer[(bounds.x, y)].symbol(),
                        if value.is_some() { " " } else { "─" }
                    );
                    if value == Some("d") {
                        assert_eq!(buffer[(bounds.x + 3, y)].symbol(), "d");
                        assert_eq!(buffer[(bounds.x + 4, y)].symbol(), " ");
                    }
                }
            }
        }
    }
}

#[test]
fn whole_pane_border_inputs_never_clear_corner_cells() {
    for width in [0, 1, 2, 3, 18, 80, 120] {
        for prefix in ["/ ", ": ", "> "] {
            for value in ["", "x", "界e\u{301}", &"long filter ".repeat(20)] {
                let mut terminal = Terminal::new(TestBackend::new(124, 10)).unwrap();
                let pane = Rect::new(2, 2, width, 6);
                let mut before = None;
                let mut surface = Rect::default();
                terminal
                    .draw(|frame| {
                        Pane::new("Example")
                            .focused(true)
                            .render(frame, pane, Theme::new(true));
                        before = Some(frame.buffer_mut().clone());
                        surface = InputLine {
                            title: "Filter",
                            prefix,
                            presentation: InputPresentation::BottomBorder,
                            active: true,
                        }
                        .render_on_border(
                            frame,
                            pane,
                            &TextInput::new(value),
                            Theme::new(true),
                        );
                    })
                    .unwrap();
                let before = before.unwrap();
                let after = terminal.backend().buffer();
                for y in 0..10 {
                    for x in 0..124 {
                        if !surface.contains(Position::new(x, y)) {
                            assert_eq!(after[(x, y)], before[(x, y)]);
                        }
                    }
                }
                if width > 0 {
                    for x in [pane.x, pane.right() - 1] {
                        assert_eq!(
                            after[(x, pane.bottom() - 1)],
                            before[(x, pane.bottom() - 1)]
                        );
                    }
                }
            }
        }
    }
}
