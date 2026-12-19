use myr::{
    event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind, WidgetEvent,
    },
    render::{Frame, Size},
    terminal::{self, Application},
};

#[derive(Default)]
struct Recorder {
    inputs: Vec<WidgetEvent>,
    size: Option<Size>,
    focused: Option<bool>,
}

impl Application for Recorder {
    fn draw(&mut self, _: &mut Frame) {}
    fn finished(&self) -> bool {
        false
    }
    fn input(&mut self, event: WidgetEvent) -> bool {
        let redraw = !matches!(event, WidgetEvent::Mouse(_));
        self.inputs.push(event);
        redraw
    }
    fn resized(&mut self, size: Size) {
        self.size = Some(size);
    }
    fn terminal_focus_changed(&mut self, focused: bool) -> bool {
        self.focused = Some(focused);
        focused
    }
}

#[test]
fn input_keeps_repeats_mouse_coordinates_and_paste_but_skips_key_releases() {
    let mut app = Recorder::default();
    let key = |kind| KeyEvent::new_with_kind(KeyCode::Left, KeyModifiers::SHIFT, kind);
    let press = key(KeyEventKind::Press);
    let repeat = key(KeyEventKind::Repeat);
    let mouse = MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: 7,
        row: 3,
        modifiers: KeyModifiers::ALT,
    };
    assert!(terminal::dispatch(&mut app, Event::Key(press)));
    assert!(terminal::dispatch(&mut app, Event::Key(repeat)));
    assert!(!terminal::dispatch(
        &mut app,
        Event::Key(key(KeyEventKind::Release))
    ));
    assert!(!terminal::dispatch(&mut app, Event::Mouse(mouse)));
    assert!(terminal::dispatch(&mut app, Event::Paste("a\nβ".into())));
    assert!(matches!(app.inputs.as_slice(), [
        WidgetEvent::Key(first), WidgetEvent::Key(second),
        WidgetEvent::Mouse(drag), WidgetEvent::Paste(text)
    ] if *first == press && *second == repeat && *drag == mouse && text == "a\nβ"));
}

#[test]
fn resize_and_terminal_focus_are_separate_from_widget_input() {
    let mut app = Recorder::default();
    assert!(terminal::dispatch(&mut app, Event::Resize(137, 41)));
    assert_eq!(app.size, Some(Size::new(137, 41)));
    assert!(!terminal::dispatch(&mut app, Event::FocusLost));
    assert_eq!(app.focused, Some(false));
    assert!(terminal::dispatch(&mut app, Event::FocusGained));
    assert_eq!(app.focused, Some(true));
    assert!(app.inputs.is_empty());
}

#[test]
fn raw_handlers_keep_their_original_signature_and_receive_releases() {
    struct Raw;
    impl Application for Raw {
        fn draw(&mut self, _: &mut Frame) {}
        fn finished(&self) -> bool {
            false
        }
        fn event(&mut self, event: myr::crossterm::event::Event) -> bool {
            matches!(event, Event::Key(key) if key.kind == KeyEventKind::Release)
        }
        fn input(&mut self, _: WidgetEvent) -> bool {
            panic!("raw event was dispatched twice");
        }
    }

    let key = KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::NONE, KeyEventKind::Release);
    assert!(terminal::dispatch(&mut Raw, Event::Key(key)));
    assert!(!terminal::dispatch(
        &mut Raw,
        Event::Key(KeyCode::Enter.into())
    ));
}
