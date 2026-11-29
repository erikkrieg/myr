use myr::{
    focus::{Focus, Kind, PaneId},
    input::TextArea,
    layout::*,
    pane::PaneHost,
    picker::{Item, Picker},
    ratatui::layout::Size,
    screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId},
    table::{Column, Direction, Table, TableSettings},
    theme::{Role, Theme},
};
use std::collections::BTreeMap;

pub const INITIAL_NOTE: &str =
    "Application-provided content\n\nAn editable note retained with this screen.";
pub const HEADER: PaneId = PaneId("header");
pub const TABLE: PaneId = PaneId("table");
pub const NOTES: PaneId = PaneId("notes");
pub const SUMMARY: PaneId = PaneId("summary");
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRoute(pub String);
impl Route for PageRoute {
    fn screen_id(&self) -> ScreenId {
        ScreenId("configured")
    }
}
pub struct Page {
    pub layout: ResolvedScreen,
    pub focus: Focus,
    pub picker: Picker<usize>,
    pub table: Table<usize>,
    pub access: PaneHost<()>,
    pub note: TextArea,
}
impl Page {
    pub fn active_focus(&self) -> &Focus {
        self.access.focus(&self.focus)
    }
    pub fn active_focus_mut(&mut self) -> &mut Focus {
        self.access.focus_mut(&mut self.focus)
    }
}
pub fn table(theme: Theme) -> Table<usize> {
    Table::new(
        vec![
            Column::text("Name", |r: &usize| {
                theme.line(format!("Sample {:03}", r + 1), Role::Text)
            })
            .sort_by(|r| *r)
            .default_sort(Direction::Ascending),
            Column::value("Value", |r: &usize| {
                theme.line((100 - r).to_string(), Role::Text)
            })
            .sort_by(|r| 100 - r),
        ],
        (0..100).map(|i| (i, i)).collect(),
        None,
    )
    .unwrap()
}
pub fn definitions() -> (PaneCatalog, Vec<ScreenSpec>) {
    let table = table(Theme::new(true));
    let catalog = PaneCatalog::new(vec![
        PaneSpec {
            name: "header".to_string().into(),
            id: HEADER,
            kind: Kind::Display,
            minimum: Size::new(24, 3),
            widget: WidgetSettings::default(),
            defaults: PanePatch {
                title: Some("status".to_string().into()),
                ..Default::default()
            },
        },
        PaneSpec {
            name: "table".to_string().into(),
            id: TABLE,
            kind: Kind::Rows,
            minimum: Size::new(30, 6),
            widget: table.layout_settings(true),
            defaults: PanePatch {
                widget: Options::object([("filter", Options::object([("enable", true.into())]))]),
                ..Default::default()
            },
        },
        PaneSpec {
            name: "notes".to_string().into(),
            id: NOTES,
            kind: Kind::Input,
            minimum: Size::new(24, 5),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        },
        PaneSpec {
            name: "summary".to_string().into(),
            id: SUMMARY,
            kind: Kind::Display,
            minimum: Size::new(24, 5),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        },
    ])
    .unwrap();
    let mut layout = LayoutSpec::new(GridSpec::rows(&[
        &["table", "notes"],
        &["table", "summary"],
    ]));
    layout.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 100).into(),
        GridSpec::rows(&[&["table"], &["summary"]]).into(),
    ));
    let mut sized = LayoutSpec::new(
        GridSpec::rows(&[&["header", "header"], &["notes", "table"]])
            .with_columns(&[Track::Fixed(28), Track::Flex(1)])
            .with_rows(&[Track::Fixed(3), Track::Flex(1)])
            .with_gaps(2, 1),
    );
    sized.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Less, 90).into(),
        GridSpec::rows(&[&["header"], &["table"]])
            .with_rows(&[Track::Fixed(3), Track::Flex(1)])
            .with_gaps(0, 1)
            .into(),
    ));
    let mut work = LayoutSpec::new(
        GridSpec::rows(&[&["header"], &["table"]])
            .with_rows(&[Track::Fixed(3), Track::Flex(1)])
            .with_gaps(0, 1),
    );
    work.variants.push((
        Condition::Compare(Dimension::Rows, Comparison::Less, 12).into(),
        GridSpec::rows(&[&["table"]]).into(),
    ));
    let mut side = LayoutSpec::new(
        GridSpec::rows(&[&["notes"], &["summary"]])
            .with_rows(&[Track::Flex(1), Track::Fixed(6)])
            .with_gaps(0, 1),
    );
    side.variants.push((
        Condition::Compare(Dimension::Rows, Comparison::Less, 16).into(),
        GridSpec::rows(&[&["summary"]]).into(),
    ));
    let groups = LayoutSpec::new(
        GridSpec::rows(&[&["work", "side"]])
            .with_columns(&[Track::Flex(1), Track::Fixed(28)])
            .with_gaps(2, 0)
            .with_group(GroupSpec::new("work", work))
            .with_group(GroupSpec::new("side", side)),
    );
    let screens = vec![
        ScreenSpec::new("Groups", groups),
        ScreenSpec::new("Sizing", sized),
        ScreenSpec::new("Floating", LayoutSpec::new(GridSpec::rows(&[&["table"]])))
            .with_floating(&["notes"]),
        ScreenSpec {
            name: "Overview".to_string().into(),
            settings: ScreenPatch::default(),
            layout,
            customizable: true,
        },
        ScreenSpec {
            name: "Table only".to_string().into(),
            settings: ScreenPatch {
                panes: BTreeMap::from([(
                    "table".into(),
                    PanePatch {
                        widget: Options::object([(
                            "sort",
                            Options::object([("direction", "descending".into())]),
                        )]),
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            },
            layout: LayoutSpec::new(GridSpec::rows(&[&["table"]])),
            customizable: true,
        },
    ];
    (catalog, screens)
}
pub struct Catalog<'a>(pub &'a Configuration, pub Theme);
impl ScreenCatalog for Catalog<'_> {
    type Route = PageRoute;
    type State = Page;
    fn definitions(&self) -> &[ScreenDefinition] {
        &[ScreenDefinition {
            id: ScreenId("configured"),
            name: "screen",
            description: "Configured screen",
            parameters: &["name"],
        }]
    }
    fn load(&self, route: &PageRoute) -> Result<Page, String> {
        let screen = self.0.screen(&route.0).ok_or("Unknown screen")?;
        let targets = screen.layout().panes();
        let initial = targets
            .iter()
            .find(|t| t.id == TABLE)
            .unwrap_or(&targets[0])
            .id;
        let focus = Focus::new(targets.clone(), initial)?;
        let mut picker = Picker::new(
            (0..100)
                .map(|i| Item::new(i, format!("Sample {:03}", i + 1), ""))
                .collect(),
        )?;
        let table = table(self.1).with_layout(
            screen
                .pane(TABLE)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap(),
        )?;
        table.sort(&mut picker.rows, None)?;
        picker.rows.move_cursor(myr::selection::Motion::First);
        Ok(Page {
            layout: screen.clone(),
            focus,
            picker,
            table,
            access: PaneHost::default(),
            note: TextArea::new(INITIAL_NOTE),
        })
    }
    fn title(&self, _route: &PageRoute, state: &Page) -> String {
        state.layout.title().value.clone()
    }
    fn resolve(&self, input: &str, _current: &PageRoute) -> Result<PageRoute, String> {
        let name = input.trim();
        self.0
            .screen(name)
            .map(|_| PageRoute(name.to_string()))
            .ok_or_else(|| format!("Unknown screen {name:?}"))
    }
    fn complete(&self, input: &str, _current: &PageRoute) -> Vec<Destination<PageRoute>> {
        self.0
            .screens()
            .filter(|s| s.name().to_lowercase().contains(&input.to_lowercase()))
            .map(|s| Destination {
                input: s.name().to_string(),
                description: s.title().value.clone(),
                route: Some(PageRoute(s.name().to_string())),
            })
            .collect()
    }
}
