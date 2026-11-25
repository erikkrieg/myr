use super::*;
use myr::screen::{Destination, Route, ScreenCatalog, ScreenDefinition, ScreenId};

const SCREEN_MODE: ScreenId = ScreenId("screenMode");
const PANE_MODE: ScreenId = ScreenId("paneMode");
const RECORD: ScreenId = ScreenId("record");
const EDIT_RECORD: ScreenId = ScreenId("editRecord");
const EXTERNAL_EDIT: ScreenId = ScreenId("externalEdit");

const DEFINITIONS: &[ScreenDefinition] = &[
    ScreenDefinition {
        id: SCREEN_MODE,
        name: "screenMode",
        description: "Screen-level input example",
        parameters: &[],
    },
    ScreenDefinition {
        id: PANE_MODE,
        name: "paneMode",
        description: "Pane-level input example",
        parameters: &[],
    },
    ScreenDefinition {
        id: RECORD,
        name: "record",
        description: "Open record details",
        parameters: &["id"],
    },
    ScreenDefinition {
        id: EDIT_RECORD,
        name: "editRecord",
        description: "Edit a record in a form",
        parameters: &["id"],
    },
    ScreenDefinition {
        id: EXTERNAL_EDIT,
        name: "externalEdit",
        description: "Edit a record using $EDITOR",
        parameters: &["id"],
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DemoRoute {
    Root(ExampleMode),
    Record {
        example: ExampleMode,
        id: usize,
    },
    Edit {
        example: ExampleMode,
        id: usize,
        kind: EditKind,
    },
}
impl DemoRoute {
    pub fn example(&self) -> ExampleMode {
        match *self {
            Self::Root(example) | Self::Record { example, .. } | Self::Edit { example, .. } => {
                example
            }
        }
    }
}
impl Route for DemoRoute {
    fn screen_id(&self) -> ScreenId {
        match self {
            Self::Root(ExampleMode::Screen) => SCREEN_MODE,
            Self::Root(ExampleMode::Pane) => PANE_MODE,
            Self::Record { .. } => RECORD,
            Self::Edit {
                kind: EditKind::Form,
                ..
            } => EDIT_RECORD,
            Self::Edit {
                kind: EditKind::External,
                ..
            } => EXTERNAL_EDIT,
        }
    }
}

pub(super) struct DemoCatalog<'a> {
    pub active: ExampleMode,
    pub records: &'a [Record],
    pub other_records: &'a [Record],
    pub theme: Theme,
}
impl DemoCatalog<'_> {
    pub fn route_title(&self, route: &DemoRoute) -> String {
        match route {
            DemoRoute::Root(example) => example.title().into(),
            DemoRoute::Record { example, id } => self
                .record(*example, *id)
                .map(|r| r.name.clone())
                .unwrap_or_else(|e| e),
            DemoRoute::Edit {
                kind: EditKind::Form,
                ..
            } => "Edit record · Form".into(),
            DemoRoute::Edit {
                kind: EditKind::External,
                ..
            } => "Edit record · $EDITOR".into(),
        }
    }
    fn records(&self, example: ExampleMode) -> &[Record] {
        if example == self.active {
            self.records
        } else {
            self.other_records
        }
    }
    fn record(&self, example: ExampleMode, id: usize) -> Result<&Record, String> {
        self.records(example)
            .get(id)
            .ok_or_else(|| format!("Record {} was not found", id.saturating_add(1)))
    }
}
impl ScreenCatalog for DemoCatalog<'_> {
    type Route = DemoRoute;
    type State = Page;
    fn definitions(&self) -> &[ScreenDefinition] {
        DEFINITIONS
    }
    fn load(&self, route: &DemoRoute) -> Result<Page, String> {
        match *route {
            DemoRoute::Root(_) => Ok(Page::records()),
            DemoRoute::Record { example, id } => {
                self.record(example, id)?;
                Ok(Page::record(id, self.records(example), self.theme))
            }
            DemoRoute::Edit { example, id, kind } => {
                let edit = EditSession::new(self.record(example, id)?, kind);
                let targets = edit.targets();
                let first = targets[0].id;
                Ok(Page {
                    screen: Screen::Edit(Box::new(edit)),
                    focus: Focus::new(targets, first).unwrap(),
                })
            }
        }
    }
    fn parent(&self, route: &DemoRoute) -> Option<DemoRoute> {
        match *route {
            DemoRoute::Root(_) => None,
            DemoRoute::Record { example, .. } => Some(DemoRoute::Root(example)),
            DemoRoute::Edit { example, id, .. } => Some(DemoRoute::Record { example, id }),
        }
    }
    fn title(&self, route: &DemoRoute, _state: &Page) -> String {
        self.route_title(route)
    }
    fn resolve(&self, input: &str, current: &DemoRoute) -> Result<DemoRoute, String> {
        let parts = input.split_whitespace().collect::<Vec<_>>();
        let Some(definition) = DEFINITIONS
            .iter()
            .find(|d| Some(d.name) == parts.first().copied())
        else {
            return Err("Choose a destination: screenMode, paneMode or record <id>".into());
        };
        if parts.len() != definition.parameters.len() + 1 {
            return Err(format!("Use goto {}", definition.usage()));
        }
        match definition.id {
            SCREEN_MODE => Ok(DemoRoute::Root(ExampleMode::Screen)),
            PANE_MODE => Ok(DemoRoute::Root(ExampleMode::Pane)),
            _ => {
                let id = parts[1]
                    .parse::<usize>()
                    .ok()
                    .and_then(|id| id.checked_sub(1))
                    .ok_or_else(|| "Record ID must be a positive whole number".to_owned())?;
                let example = current.example();
                self.record(example, id)?;
                Ok(match definition.id {
                    RECORD => DemoRoute::Record { example, id },
                    EDIT_RECORD => DemoRoute::Edit {
                        example,
                        id,
                        kind: EditKind::Form,
                    },
                    _ => DemoRoute::Edit {
                        example,
                        id,
                        kind: EditKind::External,
                    },
                })
            }
        }
    }
    fn complete(&self, input: &str, current: &DemoRoute) -> Vec<Destination<DemoRoute>> {
        let input = input.trim_start();
        if let Some((name, query)) = input.split_once(char::is_whitespace) {
            let Some(definition) = DEFINITIONS.iter().find(|d| d.name == name) else {
                return vec![];
            };
            let query = query.trim();
            if definition.parameters.is_empty() {
                return if query.is_empty() {
                    vec![Destination {
                        input: definition.name.into(),
                        description: definition.description.into(),
                        route: self.resolve(definition.name, current).ok(),
                    }]
                } else {
                    vec![]
                };
            }
            if query.split_whitespace().count() > 1
                && query.split_whitespace().all(|s| s.parse::<usize>().is_ok())
            {
                return vec![];
            }
            let mut records = self
                .records(current.example())
                .iter()
                .filter(|record| {
                    if query.chars().all(|c| c.is_ascii_digit()) {
                        (record.id + 1).to_string().starts_with(query)
                    } else {
                        fuzzy_matches(query, &record.name)
                    }
                })
                .collect::<Vec<_>>();
            records.sort_by_key(|r| ((r.id + 1).to_string() != query, r.id));
            return records
                .into_iter()
                .take(50)
                .map(|r| {
                    let input = format!("{} {}", definition.name, r.id + 1);
                    Destination {
                        route: self.resolve(&input, current).ok(),
                        input,
                        description: r.name.clone(),
                    }
                })
                .collect();
        }
        let mut definitions = DEFINITIONS
            .iter()
            .filter(|d| fuzzy_matches(input, &format!("{} {}", d.name, d.description)))
            .collect::<Vec<_>>();
        let query = input.to_ascii_lowercase();
        definitions.sort_by_key(|d| {
            let name = d.name.to_ascii_lowercase();
            (
                name != query,
                !name.starts_with(&query),
                !name.contains(&query),
                !fuzzy_matches(input, d.name),
            )
        });
        definitions
            .into_iter()
            .map(|d| Destination {
                input: if d.parameters.is_empty() {
                    d.name.into()
                } else {
                    format!("{} ", d.name)
                },
                description: if d.parameters.is_empty() {
                    d.description.into()
                } else {
                    format!("{} · {}", d.usage(), d.description)
                },
                route: self.resolve(d.name, current).ok(),
            })
            .collect()
    }
}

impl Playground {
    pub(super) fn catalog(&self) -> DemoCatalog<'_> {
        DemoCatalog {
            active: self.example,
            records: &self.state.records,
            other_records: &self.other_state.records,
            theme: self.theme,
        }
    }
    pub(super) fn visit_route(&mut self, route: DemoRoute) {
        if !self.overlays.is_empty() || self.context().mode != Mode::Normal {
            return;
        }
        let catalog = DemoCatalog {
            active: self.example,
            records: &self.state.records,
            other_records: &self.other_state.records,
            theme: self.theme,
        };
        let result = self.router.goto(route, &catalog);
        self.finish_navigation(result);
    }
    pub(super) fn visit_parent(&mut self) {
        let catalog = DemoCatalog {
            active: self.example,
            records: &self.state.records,
            other_records: &self.other_state.records,
            theme: self.theme,
        };
        let result = self.router.go_parent(&catalog);
        self.finish_navigation(result);
    }
    fn finish_navigation(&mut self, result: Result<bool, String>) {
        match result {
            Ok(true) => self.restore_example_context(),
            Ok(false) => {}
            Err(message) => {
                self.router
                    .current_mut()
                    .state
                    .focus
                    .push(
                        vec![Target::new(NOTICE, Kind::Preview)],
                        NOTICE,
                        Mode::Normal,
                    )
                    .unwrap();
                self.overlays.push(Overlay::Notice {
                    title: "Cannot open screen",
                    message,
                });
            }
        }
    }
}
