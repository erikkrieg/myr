use myr::{
    focus::{Kind, PaneId, Target},
    layout::{
        self, Comparison, Condition, Dimension, GridSpec, Layout, LayoutSpec, Overrides,
        PaneCatalog, PaneSpec, ScreenSpec, Track,
    },
    ratatui::layout::{Rect, Size},
};

pub const RECORDS: PaneId = PaneId("records");
pub const DETAILS: PaneId = PaneId("details");
pub const SUMMARY: PaneId = PaneId("summary");
pub const ACTIVITY: PaneId = PaneId("activity");
const WORK: PaneId = PaneId("work");
const SIDE: PaneId = PaneId("side");
pub const PANES: [PaneId; 4] = [RECORDS, DETAILS, SUMMARY, ACTIVITY];
pub const CHROME_ROWS: u16 = 3;

#[derive(Clone, Copy, Debug)]
pub enum Strategy {
    Flat,
    Refined,
    Nested,
}
impl Strategy {
    pub const ALL: [Self; 3] = [Self::Flat, Self::Refined, Self::Nested];
    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat grid",
            Self::Refined => "Refined flat grid",
            Self::Nested => "Nested groups",
        }
    }
}

// These slots allocate rectangles only; groups never enter the focus or widget registry.
enum Node {
    Pane(PaneId),
    Group {
        name: &'static str,
        layout: Layout,
        children: Vec<(PaneId, Node)>,
    },
}
impl Node {
    fn targets(&self, area: Rect) -> Result<Vec<Target>, String> {
        match self {
            Self::Pane(id) => Ok(vec![Target {
                area,
                ..target(*id)
            }]),
            Self::Group {
                name,
                layout,
                children,
            } => {
                let slots = layout
                    .select(area.as_size())
                    .targets(area)
                    .map_err(|e| format!("{name}: {e}"))?;
                let mut leaves = Vec::new();
                for slot in slots {
                    let child = &children
                        .iter()
                        .find(|(id, _)| *id == slot.id)
                        .expect("Prototype slot has a child")
                        .1;
                    leaves.extend(
                        child
                            .targets(slot.area)
                            .map_err(|e| format!("{name}/{e}"))?,
                    );
                }
                Ok(leaves)
            }
        }
    }
}

pub fn target(id: PaneId) -> Target {
    Target::new(
        id,
        if id == RECORDS {
            Kind::Rows
        } else {
            Kind::Preview
        },
    )
}
fn bind(spec: LayoutSpec) -> Layout {
    let catalog = PaneCatalog::new(
        PANES
            .into_iter()
            .chain([WORK, SIDE])
            .map(|id| PaneSpec {
                name: id.0.to_owned().into(),
                id,
                kind: target(id).kind,
                minimum: if PANES.contains(&id) {
                    Size::new(24, 4)
                } else {
                    Size::new(1, 1)
                },
                widget: Default::default(),
                defaults: Default::default(),
            })
            .collect(),
    )
    .unwrap();
    layout::resolve(
        &catalog,
        &[ScreenSpec::new("comparison", spec)],
        &Overrides::default(),
    )
    .unwrap()
    .screen("comparison")
    .unwrap()
    .layout()
    .clone()
}
fn columns(grid: GridSpec, sidebar: u16) -> GridSpec {
    grid.with_columns(&[Track::Flex(1), Track::Fixed(sidebar)])
}
fn simple(sidebar: u16) -> GridSpec {
    columns(
        GridSpec::rows(&[
            &["records", "summary"],
            &["details", "summary"],
            &["details", "activity"],
        ]),
        sidebar,
    )
    .with_rows(&[Track::Fixed(8), Track::Flex(1), Track::Fixed(6)])
    .with_gaps(2, 1)
}
fn refined(sidebar: u16) -> LayoutSpec {
    let mut spec = LayoutSpec::new(simple(sidebar));
    // Below the crossing, the interval between the two cuts shrinks as height grows.
    // Positive flex tracks cannot express that, so this flat fixture enumerates heights.
    let variants = [
        (
            14,
            GridSpec::rows(&[
                &["records", "summary"],
                &["records", "empty"],
                &["records", "activity"],
                &["empty", "activity"],
                &["details", "activity"],
            ])
            .with_rows(&[
                Track::Fixed(6),
                Track::Fixed(1),
                Track::Fixed(1),
                Track::Fixed(1),
                Track::Flex(1),
            ]),
        ),
        (
            15,
            GridSpec::rows(&[
                &["records", "summary"],
                &["records", "empty"],
                &["empty", "activity"],
                &["details", "activity"],
            ])
            .with_rows(&[
                Track::Fixed(7),
                Track::Fixed(1),
                Track::Fixed(1),
                Track::Flex(1),
            ]),
        ),
        (
            16,
            GridSpec::rows(&[&["records", "summary"], &["details", "activity"]])
                .with_rows(&[Track::Fixed(8), Track::Flex(1)])
                .with_gaps(2, 1),
        ),
    ];
    for (bound, grid) in variants {
        let grid = if bound == 16 {
            columns(grid, sidebar)
        } else {
            columns(grid, sidebar).with_gaps(2, 0)
        };
        spec.variants.push((
            Condition::Compare(Dimension::Rows, Comparison::Less, bound + CHROME_ROWS).into(),
            grid.into(),
        ));
    }
    spec
}
fn group(name: &'static str, grid: GridSpec, children: Vec<(PaneId, Node)>) -> Node {
    Node::Group {
        name,
        layout: bind(LayoutSpec::new(grid)),
        children,
    }
}
fn nested(sidebar: u16) -> Node {
    group(
        "root",
        columns(GridSpec::rows(&[&["work", "side"]]), sidebar).with_gaps(2, 0),
        vec![
            (
                WORK,
                group(
                    "work",
                    GridSpec::rows(&[&["records"], &["details"]])
                        .with_rows(&[Track::Fixed(8), Track::Flex(1)])
                        .with_gaps(0, 1),
                    vec![
                        (RECORDS, Node::Pane(RECORDS)),
                        (DETAILS, Node::Pane(DETAILS)),
                    ],
                ),
            ),
            (
                SIDE,
                group(
                    "side",
                    GridSpec::rows(&[&["summary"], &["activity"]])
                        .with_rows(&[Track::Flex(1), Track::Fixed(6)])
                        .with_gaps(0, 1),
                    vec![
                        (SUMMARY, Node::Pane(SUMMARY)),
                        (ACTIVITY, Node::Pane(ACTIVITY)),
                    ],
                ),
            ),
        ],
    )
}
pub struct ComparisonLayouts {
    flat: Layout,
    refined: Layout,
    nested: Node,
}
impl ComparisonLayouts {
    pub fn new(sidebar: u16) -> Self {
        Self {
            flat: bind(LayoutSpec::new(simple(sidebar))),
            refined: bind(refined(sidebar)),
            nested: nested(sidebar),
        }
    }
    pub fn targets(
        &self,
        strategy: Strategy,
        terminal: Size,
        area: Rect,
    ) -> Result<Vec<Target>, String> {
        match strategy {
            Strategy::Nested => self.nested.targets(area),
            Strategy::Flat | Strategy::Refined => {
                let layout = if matches!(strategy, Strategy::Flat) {
                    &self.flat
                } else {
                    &self.refined
                };
                layout
                    .select(terminal)
                    .targets(area)
                    .map_err(|e| e.to_string())
            }
        }
    }
}

pub fn report() {
    for sidebar in [28, 40] {
        let layouts = ComparisonLayouts::new(sidebar);
        for height in [12, 13, 14, 15, 16, 24] {
            let area = Rect::new(0, 2, 80, height);
            println!("content 80x{height}; sidebar {sidebar}");
            for strategy in Strategy::ALL {
                match layouts.targets(strategy, Size::new(80, height + CHROME_ROWS), area) {
                    Ok(targets) => println!(
                        "  {}: {}",
                        strategy.label(),
                        targets
                            .iter()
                            .map(|t| format!(
                                "{}={}x{}@{},{}",
                                t.id.0,
                                t.area.width,
                                t.area.height,
                                t.area.x,
                                t.area.y - area.y
                            ))
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                    Err(error) => println!("  {}: {error}", strategy.label()),
                }
            }
        }
    }
}
