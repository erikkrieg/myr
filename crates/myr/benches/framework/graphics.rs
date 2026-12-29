use super::Suite;
use myr::{
    graphics::{Graphic, Image},
    perf::KittyProbe,
    render::{Rect, Surface},
};

fn noise(width: u32, height: u32, mut state: u32) -> Image {
    Image::from_fn(width, height, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [r, g, b, _] = state.to_le_bytes();
        [r, g, b]
    })
    .unwrap()
}

fn frames(a: Image, b: Image) -> impl FnMut() -> usize {
    let mut surface = Surface::new(120, 34);
    let mut probe = KittyProbe::default();
    let mut first = false;
    let mut render = move || {
        first = !first;
        let source = if first { &a } else { &b };
        probe
            .draw(&mut surface, |frame| {
                frame.render_widget(Graphic::new("Chart").image(|| source.clone()), frame.area());
            })
            .unwrap()
    };
    assert!(render() > 0);
    render
}

pub(super) fn run(suite: &mut Suite) {
    suite.bench("image/copy-rgb/640x360", || {
        let image = noise(640, 360, 42);
        move || Image::rgb(640, 360, image.pixels().as_flattened().to_owned()).unwrap()
    });
    suite.measure(
        "kitty/reused/640x360",
        || {
            let a = noise(640, 360, 42);
            let mut work = frames(a.clone(), a);
            assert_eq!(work(), 0);
            work
        },
        Some,
    );
    suite.measure(
        "kitty/tiles/120",
        || {
            let tile = noise(64, 36, 42);
            let mut surface = Surface::new(120, 34);
            let mut probe = KittyProbe::default();
            let mut draw = move || {
                probe
                    .draw(&mut surface, |frame| {
                        for y in 0..10 {
                            for x in 0..12 {
                                frame.render_widget(&tile, Rect::new(x * 10, 2 + y * 3, 10, 3));
                            }
                        }
                    })
                    .unwrap()
            };
            assert!(draw() > 0);
            assert_eq!(draw(), 0);
            draw
        },
        Some,
    );
    suite.measure(
        "kitty/flat/640x360",
        || {
            let flat = |v| Image::from_fn(640, 360, |_, _| [v, 88, 122]).unwrap();
            frames(flat(73), flat(96))
        },
        Some,
    );
    suite.measure(
        "kitty/chart/640x360",
        || {
            let chart = |offset| {
                Image::from_fn(640, 360, |x, y| {
                    let value = ((x + offset) / 8 * 73) % 300;
                    if y > 340 - value && x % 8 != 0 {
                        [42, (210 - y / 3) as u8, 166]
                    } else if y % 40 == 0 {
                        [35, 52, 64]
                    } else {
                        [18, 27, 37]
                    }
                })
                .unwrap()
            };
            frames(chart(0), chart(8))
        },
        Some,
    );
    suite.measure(
        "kitty/mixed/640x360",
        || {
            let mixed = |seed| {
                let image = noise(640, 360, seed);
                Image::from_fn(640, 360, |x, y| {
                    if (90..270).contains(&y) {
                        [18, 27, 37]
                    } else {
                        image.pixels()[(y * 640 + x) as usize]
                    }
                })
                .unwrap()
            };
            frames(mixed(42), mixed(43))
        },
        Some,
    );
    for (width, height) in [(80, 45), (640, 360), (1280, 720)] {
        suite.measure(
            &format!("kitty/noise/{width}x{height}"),
            || {
                let mut work = frames(noise(width, height, 42), noise(width, height, 43));
                assert!(work() > 0);
                work
            },
            Some,
        );
    }
}
