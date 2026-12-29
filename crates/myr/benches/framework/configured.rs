use super::Suite;
use myr::{
    event::{Event, KeyCode},
    focus::{Kind, PaneId},
    layout::{self, PaneCatalog, PaneSpec, WidgetSettings},
    render::{Size, Surface},
    terminal,
};
use std::{hint::black_box, time::Instant};

#[allow(
    dead_code,
    reason = "Drive the real example without its interactive main"
)]
mod directory {
    include!("../../examples/directory/directory.rs");

    pub(super) fn ready() -> impl Reloadable {
        let mut app = App::new(None).unwrap();
        app.apply_initial_config().unwrap();
        app
    }
}

fn config(screens: usize) -> String {
    let values = (0..64).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let mut text = format!("pane records {{custom:{{values:[{values}]}}}}\n");
    for i in 0..screens {
        text.push_str(&format!(
            "screen view{i} {{title:'View {i}'}} [records] cols < 80 [records]\n"
        ));
    }
    text
}

fn key(app: &mut impl terminal::Application, down: bool) -> bool {
    let code = KeyCode::Char(if down { 'j' } else { 'k' });
    terminal::dispatch(app, Event::Key(code.into()))
}

fn populated() -> (impl terminal::Reloadable, Surface) {
    let mut app = directory::ready();
    let mut surface = Surface::new(120, 34);
    surface.draw(|frame| terminal::draw(&mut app, frame));
    assert!(surface.text().contains("Note for Ada"));
    assert!(key(&mut app, true));
    surface.draw(|frame| terminal::draw(&mut app, frame));
    assert!(surface.text().contains("Note for Bo"));
    (app, surface)
}

pub(super) fn run(suite: &mut Suite) {
    for screens in [1, 32] {
        suite.bench(&format!("config/parse/{screens}"), || {
            let text = config(screens);
            move || layout::parse("measure.myr", black_box(&text)).unwrap()
        });
        suite.bench(&format!("config/resolve/{screens}"), || {
            let catalog = PaneCatalog::new(vec![
                PaneSpec::new(PaneId("records"), Kind::Rows, Size::new(20, 5))
                    .with_settings(WidgetSettings::open(layout::Options::default())),
            ])
            .unwrap();
            let text = config(screens);
            let app = layout::parse("measure.myr", &text)
                .unwrap()
                .application(&catalog)
                .unwrap();
            let document = layout::parse("measure.myr", &text).unwrap();
            move || app.resolve(black_box(&document.overrides)).unwrap()
        });
    }
    suite.bench("surface/empty/120x34", || {
        let mut surface = Surface::new(120, 34);
        move || {
            black_box(surface.draw(|_| {}));
        }
    });
    suite.bench("directory/start", || directory::ready);
    suite.bench("directory/tick", || {
        let (mut app, _) = populated();
        move || terminal::tick_configured(&mut app, Instant::now())
    });
    suite.bench("directory/key", || {
        let (mut app, _) = populated();
        let mut down = true;
        move || {
            down = !down;
            key(&mut app, down)
        }
    });
    suite.bench("directory/draw", || {
        let (mut app, mut surface) = populated();
        move || {
            black_box(surface.draw(|frame| terminal::draw(&mut app, frame)));
        }
    });
    suite.bench("directory/key-and-draw", || {
        let (mut app, mut surface) = populated();
        let mut down = true;
        move || {
            down = !down;
            black_box(key(&mut app, down));
            black_box(surface.draw(|frame| terminal::draw(&mut app, frame)));
        }
    });
}
