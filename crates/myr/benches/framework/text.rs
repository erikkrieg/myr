use super::Suite;
use myr::{
    Widget,
    keys::Action,
    render::{Line, Paragraph, Surface, Wrap},
    scroll::ScrollState,
    text::{SemanticLine, TextView, search},
    theme::{Role, Theme},
    widget::{Event, Outcome, View},
};
use std::{hint::black_box, time::Instant};

fn lines(count: usize) -> Vec<Line<'static>> {
    (0..count)
        .map(|i| {
            let status = if i % 20 == 0 { "warning" } else { "success" };
            let message =
                "a synthetic line with enough words to wrap when displayed in a log pane.";
            format!("Record {i:05} · {status} · {message}").into()
        })
        .collect()
}

fn find_warnings(view: &mut TextView<'_>) {
    for event in [
        Event::Action(search::FORWARD, 1),
        Event::Paste("warning".into()),
        Event::Action(Action::Accept, 1),
    ] {
        assert_eq!(view.event(event, Instant::now()), Outcome::Handled);
    }
}

fn draw(surface: &mut Surface, view: &mut impl Widget) {
    black_box(surface.draw(|frame| {
        let area = frame.area();
        view.render(
            frame,
            View {
                area,
                outer: area,
                focused: true,
                bordered: false,
                theme: Theme::new(true),
            },
        );
    }));
}

pub(super) fn run(suite: &mut Suite) {
    for count in [100, 1_000, 10_000] {
        for (case, wrap, find) in [
            ("clip", false, false),
            ("wrap", true, false),
            ("search", true, true),
        ] {
            suite.bench(&format!("text/{case}/{count}"), || {
                let lines = lines(count);
                let mut scroll = ScrollState::default();
                let mut surface = Surface::new(80, 24);
                let mut view = TextView::new(&lines, &mut scroll);
                view.settings.wrap = wrap;
                if find {
                    find_warnings(&mut view);
                }
                draw(&mut surface, &mut view);
                assert!(surface.text().contains("Record"));
                move || {
                    let mut view = TextView::new(&lines, &mut scroll);
                    view.settings.wrap = wrap;
                    draw(&mut surface, &mut view);
                }
            });
        }
    }
    suite.bench("text/semantic-preview/640", || {
        let lines: Vec<_> = lines(640)
            .into_iter()
            .map(|line| SemanticLine::new(line, Role::Text))
            .collect();
        let mut scroll = ScrollState::default();
        let mut surface = Surface::new(80, 24);
        move || draw(&mut surface, &mut TextView::semantic(&lines, &mut scroll))
    });
    suite.bench("text/wrap-end/10000", || {
        let lines = lines(10_000);
        let mut scroll = ScrollState::default();
        let mut surface = Surface::new(80, 24);
        draw(&mut surface, &mut TextView::new(&lines, &mut scroll));
        scroll.scroll(i32::MAX);
        draw(&mut surface, &mut TextView::new(&lines, &mut scroll));
        assert!(surface.text().contains("Record 09999"));
        move || draw(&mut surface, &mut TextView::new(&lines, &mut scroll))
    });
    suite.bench("text/first-draw/10000", || {
        let lines = lines(10_000);
        let mut surface = Surface::new(80, 24);
        move || {
            draw(
                &mut surface,
                &mut TextView::new(&lines, &mut ScrollState::default()),
            )
        }
    });
    suite.bench("text/scroll/10000", || {
        let lines = lines(10_000);
        let mut surface = Surface::new(80, 24);
        let mut scroll = ScrollState::default();
        scroll.restore_offset(10_000);
        let mut delta = 1;
        move || {
            draw(&mut surface, &mut TextView::new(&lines, &mut scroll));
            if !scroll.scroll(delta) {
                delta = -delta;
            }
        }
    });
    suite.bench("text/edit/10000", || {
        let mut lines = lines(10_000);
        let mut other = Line::raw("Short replacement");
        let mut surface = Surface::new(80, 24);
        let mut scroll = ScrollState::default();
        move || {
            std::mem::swap(&mut lines[5000], &mut other);
            scroll.restore_offset(usize::MAX);
            draw(&mut surface, &mut TextView::new(&lines, &mut scroll));
        }
    });
    suite.bench("text/search-jump/10000", || {
        let lines = lines(10_000);
        let mut surface = Surface::new(80, 24);
        let mut scroll = ScrollState::default();
        let mut view = TextView::new(&lines, &mut scroll);
        find_warnings(&mut view);
        draw(&mut surface, &mut view);
        move || {
            let mut view = TextView::new(&lines, &mut scroll);
            view.event(Event::Action(search::NEXT, 250), Instant::now());
            draw(&mut surface, &mut view);
        }
    });
    suite.bench("text/search-input/10000", || {
        let lines = lines(10_000);
        let mut scroll = ScrollState::default();
        move || find_warnings(&mut TextView::new(&lines, &mut scroll))
    });
    suite.bench("text/clone/10000", || {
        let lines = lines(10_000);
        move || lines.clone()
    });
    suite.bench("text/count-wrapped/10000", || {
        let paragraph = Paragraph::new(lines(10_000)).wrap(Wrap { trim: false });
        move || paragraph.line_count(black_box(78))
    });
}
