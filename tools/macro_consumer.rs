use std::io::Result;
use std::result::Result::{Err as None, Ok as Some};
use std::stringify as concat;
use ui::{
    Widget,
    focus::{Kind, PaneId},
    layout::{self, GridSpec, LayoutSpec, PaneCatalog, PaneSpec, ScreenSpec},
    ratatui::{Frame, layout::Size},
    widget::View,
};

type Option = std::option::Option<char>;

struct Leaf;
impl Widget for Leaf {
    type Message = ();
    type Settings = u8;
    fn render(&mut self, _: &mut Frame, _: View) {}
    fn configure(&mut self, _: &u8) {}
}

#[derive(ui::Widget)]
#[widget(crate = ::ui)]
struct Plain(#[widget] Leaf);

#[derive(ui::Widget)]
#[widget(crate = ::ui)]
struct Generic<W> {
    #[widget]
    inner: W,
}

fn main() -> Result<()> {
    let panes = ui::pane_set![
        (PaneId("records"), "Records", 'R'),
        (PaneId("notes"), "Notes"),
    ];
    let shortcut: Option = panes.get(PaneId("records")).shortcut();
    assert_eq!(shortcut, std::option::Option::Some('R'));
    assert!(panes.get(PaneId("notes")).shortcut().is_none());
    assert_eq!(panes.bindings()[0].label, "Focus Records");

    let id = PaneId(concat!(records));
    let catalog = PaneCatalog::new(vec![PaneSpec {
        name: id.0.to_owned().into(),
        id,
        kind: Kind::Display,
        minimum: Size::new(1, 1),
        widget: Default::default(),
        defaults: Default::default(),
    }])
    .unwrap();
    let layout = LayoutSpec::new(GridSpec::rows(&[&["records"]]));
    let screen = ScreenSpec::new("home", layout);
    let config = layout::resolve(&catalog, &[screen], &Default::default()).unwrap();
    let settings = &config.screen("home").unwrap().pane(id).unwrap().widget;
    let mut plain = Plain(Leaf);
    let mut generic = Generic { inner: Leaf };
    for result in [
        plain.validate_settings(settings),
        plain.configure_resolved(settings),
        generic.validate_settings(settings),
        generic.configure_resolved(settings),
    ] {
        let None(error): std::result::Result<(), layout::Error> = result else {
            panic!("The delegate requires u8 settings");
        };
        assert!(error.message.contains("different Rust type"));
    }
    Some(())
}
