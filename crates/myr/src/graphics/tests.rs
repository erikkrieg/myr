use super::*;
use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};

#[test]
fn rgb_requires_exact_nonempty_rows() {
    assert!(Image::rgb(0, 3, Vec::new()).is_none());
    assert!(Image::rgb(3, 0, Vec::new()).is_none());
    assert!(Image::rgb(u32::MAX, u32::MAX, Vec::new()).is_none());
    assert!(Image::rgb(1, 1, vec![1, 2, 3, 4]).is_none());
    assert!(Image::rgb(2, 1, vec![1, 2, 3]).is_none());
    assert!(Image::rgb(2, 1, vec![1; 6]).is_some());
}

#[test]
fn procedural_pixels_are_sampled_once_per_coordinate_in_row_order() {
    let mut visits = Vec::new();
    let image = Image::from_fn(3, 2, |x, y| {
        visits.push((x, y));
        [x as u8, y as u8, 42]
    })
    .unwrap();
    assert_eq!(visits, [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]);
    let expected = vec![0, 0, 42, 1, 0, 42, 2, 0, 42, 0, 1, 42, 1, 1, 42, 2, 1, 42];
    assert_eq!(image.size(), [3, 2]);
    assert_eq!(image.pixels()[3], [0, 1, 42]);
    assert_eq!(image.pixels().as_flattened(), expected);
    assert!(Some(image) == Image::rgb(3, 2, expected));
}

#[test]
fn shared_and_recreated_images_have_the_same_key_but_collisions_still_compare_pixels() {
    let image = Image::rgb(2, 1, vec![1; 6]).unwrap();
    let duplicate = Image::from_fn(2, 1, |_, _| [1; 3]).unwrap();
    let mut different = Image::rgb(2, 1, vec![2; 6]).unwrap();
    different.fingerprint = image.fingerprint;
    let reshaped = Image::rgb(1, 2, vec![1; 6]).unwrap();
    let mut keys = std::collections::HashSet::from([image.clone()]);
    assert!(!keys.insert(image));
    assert!(!keys.insert(duplicate));
    assert!(keys.insert(different));
    assert!(keys.insert(reshaped));
}

#[test]
fn invalid_dimensions_never_call_the_pixel_producer() {
    for (width, height) in [(0, 2), (1, 0), (u32::MAX, u32::MAX), (u32::MAX, 1 << 30)] {
        assert!(Image::from_fn(width, height, |_, _| panic!("sampled an invalid image")).is_none());
    }
}

#[test]
fn a_plain_backend_always_gets_the_styled_fallback_without_generating_art() {
    use ratatui::style::{Color, Style};
    let mut terminal = Terminal::new(TestBackend::new(14, 2)).unwrap();
    terminal
        .draw(|frame| {
            let fallback = Paragraph::new("Lake").style(Style::default().fg(Color::Blue));
            let photo = Graphic::new(fallback).image(|| -> Image { panic!("decoded a photo") });
            frame.render_widget(photo, Rect::new(3, 0, 6, 1));
            frame.render_widget(Graphic::new("Text"), Rect::new(3, 1, 6, 1));
        })
        .unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(3, 0)].symbol(), "L");
    assert_eq!(buf[(6, 0)].fg, Color::Blue);
    assert_eq!(buf[(3, 1)].symbol(), "T");
}

#[cfg(not(feature = "kitty"))]
#[test]
fn a_text_build_can_use_the_same_mode_api() {
    let mut mode = Mode::detect().with_preference(crate::layout::GraphicsPreference::Kitty);
    assert!(!mode.is_available());
    assert!(!mode.is_enabled());
    assert!(!mode.toggle());
}

#[cfg(feature = "kitty")]
mod backend {
    use super::*;
    use crate::layout::GraphicsPreference;
    use base64::{Engine, engine::general_purpose::STANDARD};

    fn detect(env: &[(&str, &str)]) -> Mode {
        Mode::from_env(|key| {
            env.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn detection_agrees_with_the_standalone_runner_and_respects_explicit_text() {
        for vars in [
            &[("TERM_PROGRAM", "rex"), ("TERM", "xterm-256color")][..],
            &[("TERM", "xterm-kitty")],
            &[("KITTY_WINDOW_ID", "2")],
            &[("MYR_KITTY", "1")],
        ] {
            let detected = detect(vars);
            assert!(detected.is_available() && detected.is_enabled());
            let mut mode = detected.with_preference(GraphicsPreference::Text);
            assert!(mode.is_available() && !mode.is_enabled());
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

    fn present(renderer: &mut Renderer, draw: impl FnOnce(&mut Buffer)) -> String {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 6));
        let frame = FrameImages::begin(true);
        draw(&mut buffer);
        let mut out = Vec::new();
        let written = renderer.present(&mut out, frame, &buffer).unwrap();
        assert_eq!(written, out.len());
        String::from_utf8(out).unwrap()
    }

    fn tile() -> Image {
        Image::rgb(1, 1, vec![10, 20, 30]).unwrap()
    }

    #[test]
    fn background_uses_a_separate_layer_and_survives_changes_above_it() {
        let mut renderer = Renderer::default();
        let foreground = |buf: &mut Buffer| tile().render(Rect::new(1, 2, 3, 2), buf);
        let draw = |buf: &mut Buffer| {
            FrameImages::set_background(&Wallpaper::sample());
            foreground(buf);
        };
        let shown = present(&mut renderer, draw);
        assert!(shown.contains("a=t,t=d,f=100,"));
        assert!(shown.contains("c=12,r=6,C=1,z=-1073741825,"));
        assert!(shown.contains("c=3,r=2,C=1,z=1,"));
        assert!(present(&mut renderer, draw).is_empty());
        let changed = present(&mut renderer, |buf| {
            draw(buf);
            buf[(0, 0)].set_symbol("!");
            FrameImages::cover(Rect::new(0, 0, 5, 4));
        });
        assert_eq!(changed.matches("a=d,d=I,").count(), 1);
        assert!(!changed.contains("a=t,"));
        let restored = present(&mut renderer, draw);
        assert!(restored.contains("z=1,"));
        assert!(!restored.contains("z=-"));
        let removed = present(&mut renderer, foreground);
        assert_eq!(removed.matches("a=d,d=I,").count(), 1);
        assert!(!removed.contains("a=t,"));
        assert!(present(&mut renderer, foreground).is_empty());
    }

    #[test]
    fn background_follows_frame_size_and_graphics_availability() {
        let mut renderer = Renderer::default();
        let mut paint = |area, enabled| {
            let frame = FrameImages::begin(enabled);
            FrameImages::set_background(&Wallpaper::sample());
            assert_eq!(FrameImages::has_background(), enabled);
            let mut out = Vec::new();
            renderer
                .present(&mut out, frame, &Buffer::empty(area))
                .unwrap();
            String::from_utf8(out).unwrap()
        };
        let small = Rect::new(0, 0, 12, 6);
        let large = Rect::new(0, 0, 80, 24);
        assert!(paint(small, true).contains("c=12,r=6,"));
        let resized = paint(large, true);
        assert!(resized.contains("a=d,d=I,"));
        assert!(resized.contains("a=t,"));
        assert!(resized.contains("c=80,r=24,"));
        assert!(paint(large, true).is_empty());
        assert!(paint(large, false).contains("a=d,d=I,"));
        assert!(paint(large, false).is_empty());
    }

    #[test]
    fn disabled_and_clipped_targets_never_generate_images() {
        let mut renderer = Renderer::default();
        let draw = |area: Rect, buffer: &mut Buffer| {
            Graphic::new("A")
                .image(|| -> Image { panic!("unavailable") })
                .render(area, buffer);
        };
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 3));
        let disabled = FrameImages::begin(false);
        draw(buf.area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "A");
        let mut out = Vec::new();
        renderer.present(&mut out, disabled, &buf).unwrap();
        assert!(out.is_empty());
        assert!(
            present(&mut renderer, |buf| {
                draw(Rect::new(1, 1, 0, 1), buf);
                draw(Rect::new(11, 3, 2, 1), buf);
            })
            .is_empty()
        );
    }

    #[test]
    fn a_graphic_can_show_cached_pixels_then_return_to_text_when_the_image_is_absent() {
        let mut renderer = Renderer::default();
        let rect = Rect::new(3, 1, 5, 2);
        let image = tile();
        let shown = present(&mut renderer, |buf| {
            Graphic::new("Lake").image(|| image).render(rect, buf);
            assert_eq!(buf[(3, 1)].symbol(), "L");
        });
        assert!(shown.contains("m=0;ChQe"));
        assert!(shown.contains("c=5,r=2,"));
        let missing = present(&mut renderer, |buf| {
            Graphic::new("Lake").image(|| None).render(rect, buf);
            assert_eq!(buf[(6, 1)].symbol(), "e");
        });
        assert!(missing.contains("a=d,d=I,"));
        assert!(!missing.contains("a=t,") && !missing.contains("a=p,"));
    }

    #[test]
    fn a_nested_render_in_the_image_callback_restores_the_outer_frame() {
        let mut calls = 0;
        let outer = present(&mut Renderer::default(), |buf| {
            Graphic::new("Outer")
                .image(|| {
                    calls += 1;
                    let inner = present(&mut Renderer::default(), |inner_buf| {
                        Graphic::new("Inner")
                            .image(tile)
                            .render(inner_buf.area, inner_buf);
                    });
                    assert!(inner.contains("c=12,r=6,"));
                    Some(tile())
                })
                .render(Rect::new(0, 1, 5, 1), buf);
        });
        assert_eq!(calls, 1);
        assert!(outer.contains("c=5,r=1,"));
        assert_eq!(outer.matches("a=p,").count(), 1);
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

    #[cfg(feature = "kitty-zlib")]
    #[test]
    fn compressed_frames_decode_losslessly_and_incompressible_frames_stay_raw() {
        let mut x = 17_u32;
        let noise: Vec<u8> = (0..512 * 512 * 3)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        let mut mixed = noise.clone();
        for block in mixed[256 * 1024..512 * 1024].chunks_exact_mut(512) {
            block.copy_from_slice(&noise[..512]);
        }
        let mut renderer = Renderer::default();
        for (side, pixels, compressed) in [
            (64, vec![1; 64 * 64 * 3], false),
            (128, noise[..8192].repeat(6), true),
            (128, noise[..128 * 128 * 3].to_vec(), false),
            (512, noise[..8192].repeat(96), true),
            (512, noise, false),
            (512, mixed, true),
        ] {
            let image = Image::rgb(side, side, pixels.clone()).unwrap();
            let out = present(&mut renderer, |buf| image.render(buf.area, buf));
            let mut bytes = Vec::new();
            for part in out.split("\x1b_G").skip(1).filter(|s| s.contains("m=")) {
                let (header, data) = part
                    .split_once("\x1b\\")
                    .unwrap()
                    .0
                    .split_once(';')
                    .unwrap();
                assert_eq!(header.contains("o=z,"), compressed && bytes.is_empty());
                assert!(data.len() <= 4096);
                bytes.extend(STANDARD.decode(data).unwrap());
            }
            if compressed {
                assert!(bytes.len() > 3072 && bytes.len() < pixels.len());
                bytes = miniz_oxide::inflate::decompress_to_vec_zlib(&bytes).unwrap();
            }
            assert_eq!(pixels, bytes);
        }
    }

    #[test]
    fn changing_fallback_or_clipping_removes_a_placement_and_preserves_dialog_text() {
        let mut renderer = Renderer::default();
        let rect = Rect::new(3, 2, 4, 2);
        let draw = |buf: &mut Buffer| {
            Graphic::new(Paragraph::new("Text"))
                .image(tile)
                .render(rect, buf);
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
}
