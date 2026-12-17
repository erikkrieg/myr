use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};

fn detect(env: &[(&str, &str)]) -> Mode {
    Mode::from_env(|key| {
        env.iter()
            .find(|(k, _)| *k == key)
            .map(|(_, value)| value.to_string())
    })
}

#[test]
fn detect_offers_text_first_in_rex_and_kitty_without_consuming_input() {
    for vars in [
        &[("TERM_PROGRAM", "rex"), ("TERM", "xterm-256color")][..],
        &[("TERM", "xterm-kitty")],
        &[("KITTY_WINDOW_ID", "2")],
        &[("MYR_KITTY", "1")],
    ] {
        let mut mode = detect(vars);
        assert_eq!(mode, Mode::Text);
        assert_eq!(
            mode.with_preference(GraphicsPreference::Kitty),
            Mode::Graphics
        );
        assert_eq!(
            Mode::Graphics.with_preference(GraphicsPreference::Text),
            Mode::Text
        );
        assert!(mode.toggle());
        assert_eq!(mode, Mode::Graphics);
        assert!(mode.toggle());
        assert_eq!(mode, Mode::Text);
    }
}

#[test]
fn unsupported_or_disabled_terminals_never_toggle() {
    for vars in [
        &[("TERM", "xterm-256color")][..],
        &[("TERM_PROGRAM", "rex"), ("MYR_KITTY", "0")],
        &[("TERM", "xterm-kitty"), ("NO_COLOR", "")],
        &[("TERM_PROGRAM", "rex"), ("TERM", "screen-256color")],
        &[("MYR_KITTY", "1"), ("TMUX", "1")],
        &[("MYR_KITTY", "1"), ("TERM", "dumb")],
    ] {
        let mut mode = detect(vars);
        assert_eq!(
            mode.with_preference(GraphicsPreference::Kitty),
            Mode::Unavailable
        );
        assert!(!mode.toggle());
        assert_eq!(mode, Mode::Unavailable);
    }
}

#[test]
fn rgb_requires_exact_nonempty_rows() {
    assert!(Image::rgb(0, 3, Vec::new()).is_none());
    assert!(Image::rgb(3, 0, Vec::new()).is_none());
    assert!(Image::rgb(u32::MAX, u32::MAX, Vec::new()).is_none());
    assert!(Image::rgb(1, 1, vec![1, 2, 3, 4]).is_none());
    assert!(Image::rgb(2, 1, vec![1, 2, 3]).is_none());
    assert!(Image::rgb(2, 1, vec![1; 6]).is_some());
}

fn present(renderer: &mut Renderer, draw: impl FnOnce(&mut Buffer)) -> String {
    let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 6));
    let frame = FrameImages::begin(true);
    draw(&mut buffer);
    let mut out = Vec::new();
    renderer.present(&mut out, frame, &buffer).unwrap();
    String::from_utf8(out).unwrap()
}

fn tile() -> Image {
    Image::rgb(1, 1, vec![10, 20, 30]).unwrap()
}

#[test]
fn text_frames_ignore_unconditional_images_and_retire_old_placements() {
    let mut renderer = Renderer::default();
    let area = Rect::new(1, 2, 3, 1);
    let first = present(&mut renderer, |buffer| tile().render(area, buffer));
    assert!(first.contains("a=p,"));

    let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 6));
    let frame = FrameImages::begin(false);
    Paragraph::new("RGB").render(area, &mut buffer);
    tile().render(area, &mut buffer);
    let mut out = Vec::new();
    renderer.present(&mut out, frame, &buffer).unwrap();
    let commands = String::from_utf8(out).unwrap();
    assert!(commands.contains("a=d,d=I,"));
    assert!(!commands.contains("a=p,") && !commands.contains("a=t,"));
    assert_eq!(buffer[(1, 2)].symbol(), "R");
}

#[test]
fn uploads_once_places_each_copy_and_frees_only_owned_images() {
    let mut renderer = Renderer::default();
    let a = Rect::new(0, 0, 3, 1);
    let b = Rect::new(5, 3, 2, 2);
    let draw = |buf: &mut Buffer| {
        tile().render(a, buf);
        tile().render(b, buf);
    };
    let first = present(&mut renderer, draw);
    let id = first
        .split_once(",i=")
        .unwrap()
        .1
        .split(',')
        .next()
        .unwrap();
    assert_eq!(first.matches("a=t,").count(), 1);
    assert_eq!(first.matches("a=p,").count(), 2);
    assert!(first.contains("s=1,v=1,q=2,m=0;ChQe\x1b\\"));
    assert!(first.contains(&format!(
        "\x1b[1;1H\x1b_Ga=p,i={id},p=1,c=3,r=1,C=1,z=1,q=2;"
    )));
    assert!(first.contains(&format!(
        "\x1b[4;6H\x1b_Ga=p,i={id},p=196614,c=2,r=2,C=1,z=1,q=2;"
    )));
    assert!(present(&mut renderer, draw).is_empty());
    assert_eq!(
        present(&mut renderer, |buf| tile().render(b, buf)),
        format!("\x1b_Ga=d,d=i,i={id},p=1,q=2;\x1b\\")
    );
    assert_eq!(
        present(&mut renderer, |_| {}),
        format!("\x1b_Ga=d,d=I,i={id},q=2;\x1b\\")
    );
    assert!(present(&mut renderer, |_| {}).is_empty());
}

#[test]
fn large_rgb_uploads_use_aligned_chunks_and_quiet_continuations() {
    let pixels: Vec<u8> = (0..6150).map(|i| (i % 256) as u8).collect();
    let image = Image::rgb(41, 50, pixels.clone()).unwrap();
    let out = present(&mut Renderer::default(), |buf| image.render(buf.area, buf));
    let chunks: Vec<_> = out
        .split("\x1b_G")
        .skip(1)
        .filter(|part| part.contains("m="))
        .map(|part| {
            part.split_once("\x1b\\")
                .unwrap()
                .0
                .split_once(';')
                .unwrap()
        })
        .collect();
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].1.len(), 4096);
    assert_eq!(chunks[1].1.len(), 4096);
    assert!(chunks[0].0.ends_with("q=2,m=1"));
    assert_eq!(chunks[1].0, "q=2,m=1");
    assert_eq!(chunks[2].0, "q=2,m=0");
    let encoded: String = chunks.iter().map(|(_, payload)| *payload).collect();
    assert_eq!(STANDARD.decode(encoded).unwrap(), pixels);
}

#[test]
fn changing_fallback_or_clipping_removes_a_placement_and_preserves_dialog_text() {
    let mut renderer = Renderer::default();
    let rect = Rect::new(3, 2, 4, 2);
    let draw = |buf: &mut Buffer| {
        Paragraph::new("Text").render(rect, buf);
        tile().render(rect, buf);
    };
    assert!(present(&mut renderer, draw).contains("a=p"));
    let covered = present(&mut renderer, |buf| {
        draw(buf);
        Paragraph::new("Help").render(rect, buf);
        assert_eq!(buf[(3, 2)].symbol(), "H");
    });
    assert!(covered.contains("a=d,d=I"));
    assert!(
        present(&mut renderer, |buf| tile()
            .render(Rect::new(10, 5, 3, 2), buf))
        .is_empty()
    );
    assert!(present(&mut renderer, draw).contains("a=t"));
    let mut out = Vec::new();
    renderer.clear(&mut out).unwrap();
    assert!(String::from_utf8(out).unwrap().contains("a=d,d=I"));
    assert!(present(&mut renderer, draw).contains("a=t"));
}

#[test]
fn plain_and_nested_draws_keep_the_outer_text_and_requests() {
    let mut plain = Terminal::new(TestBackend::new(12, 6)).unwrap();
    let draw = |frame: &mut ratatui::Frame| {
        frame.render_widget(Paragraph::new("Sky"), frame.area());
        frame.render_widget(&tile(), frame.area());
    };
    plain.draw(draw).unwrap();
    assert_eq!(plain.backend().buffer()[(0, 0)].symbol(), "S");
    let outer = present(&mut Renderer::default(), |buf| {
        tile().render(Rect::new(0, 2, 3, 3), buf);
        let inner = present(&mut Renderer::default(), |buf| tile().render(buf.area, buf));
        assert!(inner.contains("c=12,r=6,"));
    });
    assert!(outer.contains("c=3,r=3,"));
    assert!(!outer.contains("c=12,r=6,"));
}

#[test]
fn top_image_wins_and_resize_reinstalls_even_an_unmoved_placement() {
    let mut renderer = Renderer::default();
    let draw = |buf: &mut Buffer| {
        tile().render(Rect::new(1, 2, 2, 1), buf);
        Image::rgb(1, 1, vec![255; 3])
            .unwrap()
            .render(Rect::new(2, 1, 4, 2), buf);
    };
    let before = present(&mut renderer, draw);
    assert_eq!(before.matches("a=p").count(), 1);
    assert!(before.contains("c=4,r=2,"));
    assert!(present(&mut renderer, draw).is_empty());
    let mut buffer = Buffer::empty(Rect::new(0, 0, 20, 10));
    let frame = FrameImages::begin(true);
    draw(&mut buffer);
    let mut out = Vec::new();
    renderer.present(&mut out, frame, &buffer).unwrap();
    let after = String::from_utf8(out).unwrap();
    assert!(after.contains("a=d,d=I"));
    assert!(after.contains("a=p"));
}
