use super::*;
use myr::screen::{Destination, Route as ScreenRoute, ScreenDefinition, ScreenId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadCommands {
    Pane,
    Screen,
}
impl LoadCommands {
    pub fn target(self, pane: PaneId) -> RefreshTarget {
        match self {
            Self::Pane => RefreshTarget::Pane(pane),
            Self::Screen => RefreshTarget::Screen,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pane => "Pane commands",
            Self::Screen => "Screen commands",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    List,
    Record(u8, LoadCommands),
    Edit(u8, LoadCommands),
}
impl Route {
    pub fn commands(&self) -> LoadCommands {
        match self {
            Self::Record(_, commands) | Self::Edit(_, commands) => *commands,
            Self::List => LoadCommands::Pane,
        }
    }
    pub fn history_context(&self) -> String {
        match self {
            Self::List => "List".into(),
            Self::Record(id, mode) => format!("Record({id}) · {}", mode.label()),
            Self::Edit(id, mode) => format!("Edit({id}) · {}", mode.label()),
        }
    }
}
impl ScreenRoute for Route {
    fn screen_id(&self) -> ScreenId {
        ScreenId(match self {
            Self::List => "list",
            Self::Record(_, LoadCommands::Pane) => "record",
            Self::Record(_, LoadCommands::Screen) => "screenRecord",
            Self::Edit(..) => "edit",
        })
    }
}
pub enum Page {
    List,
    Record {
        id: u8,
        data: Resource<Record>,
        context: Resource<String>,
    },
    Edit {
        record: Record,
        form: Form,
        saving: Option<RequestId>,
        feedback: String,
    },
}
impl Page {
    pub fn record(&self) -> Option<&Record> {
        match self {
            Self::List => None,
            Self::Record { data, .. } => data.value(),
            Self::Edit { record: r, .. } => Some(r),
        }
    }
    pub fn protected(&self) -> bool {
        matches!(self, Self::Edit { form, saving, .. } if form.is_dirty() || saving.is_some())
    }
    pub fn edit(record: Record) -> Self {
        Self::edit_with_feedback(record, String::new())
    }
    fn edit_with_feedback(record: Record, feedback: String) -> Self {
        let form = Form::new(vec![Field::new(NAME, "Name", &record.name)])
            .unwrap()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap();
        Self::Edit {
            record,
            form,
            saving: None,
            feedback,
        }
    }
    pub fn finish_save(&mut self, request: RequestId, result: &Result<Record, String>) {
        if let Self::Edit {
            saving, feedback, ..
        } = self
            && *saving == Some(request)
        {
            match result {
                Ok(saved) => {
                    let message = format!("Saved revision {}", saved.revision);
                    *self = Self::edit_with_feedback(saved.clone(), message);
                }
                Err(error) => {
                    *saving = None;
                    feedback.clone_from(error);
                }
            }
        }
    }
}
pub struct Catalog<'a>(pub &'a BTreeMap<u8, Record>);
impl ScreenCatalog for Catalog<'_> {
    type Route = Route;
    type State = Page;
    fn definitions(&self) -> &[ScreenDefinition] {
        const DEFINITIONS: &[ScreenDefinition] = &[
            ScreenDefinition {
                id: ScreenId("list"),
                name: "records",
                description: "All synthetic records",
                parameters: &[],
            },
            ScreenDefinition {
                id: ScreenId("record"),
                name: "record",
                description: "Load a record in the background",
                parameters: &["id"],
            },
            ScreenDefinition {
                id: ScreenId("screenRecord"),
                name: "screenRecord",
                description: "Record with screen-scoped refresh",
                parameters: &["id"],
            },
            ScreenDefinition {
                id: ScreenId("edit"),
                name: "edit",
                description: "Edit a cached record",
                parameters: &["id"],
            },
        ];
        DEFINITIONS
    }
    fn load(&self, route: &Route) -> Result<Page, String> {
        match route {
            Route::List => Ok(Page::List),
            Route::Record(id, _) | Route::Edit(id, _) => {
                let record = self.0.get(id).cloned().ok_or("Record not found")?;
                Ok(if matches!(route, Route::Edit(..)) {
                    Page::edit(record)
                } else {
                    Page::Record {
                        id: *id,
                        data: Resource::default(),
                        context: Resource::default(),
                    }
                })
            }
        }
    }
    fn parent(&self, route: &Route) -> Option<Route> {
        match route {
            Route::List => None,
            Route::Record(..) => Some(Route::List),
            Route::Edit(id, commands) => Some(Route::Record(*id, *commands)),
        }
    }
    fn title(&self, route: &Route, state: &Page) -> String {
        match route {
            Route::List => "Records".into(),
            Route::Record(id, _) => state
                .record()
                .map(|r| r.name.clone())
                .unwrap_or_else(|| format!("Record {id}")),
            Route::Edit(..) => "Edit record".into(),
        }
    }
    fn resolve(&self, input: &str, current: &Route) -> Result<Route, String> {
        let parts: Vec<_> = input.split_whitespace().collect();
        match parts.as_slice() {
            ["records"] => Ok(Route::List),
            [kind @ ("record" | "screenRecord" | "edit"), id] => {
                let id = id
                    .parse::<u8>()
                    .ok()
                    .filter(|id| self.0.contains_key(id))
                    .ok_or("Use a record ID from 1 to 3")?;
                Ok(if *kind == "edit" {
                    Route::Edit(id, current.commands())
                } else {
                    Route::Record(
                        id,
                        if *kind == "screenRecord" {
                            LoadCommands::Screen
                        } else {
                            LoadCommands::Pane
                        },
                    )
                })
            }
            _ => Err("Use go records, record <id>, screenRecord <id>, or edit <id>".into()),
        }
    }
    fn complete(&self, input: &str, current: &Route) -> Vec<Destination<Route>> {
        let candidates = std::iter::once(("records".into(), "All records".into())).chain(
            self.0.values().flat_map(|r| {
                [
                    (
                        format!("record {}", r.id),
                        format!("{} · pane refresh", r.name),
                    ),
                    (
                        format!("screenRecord {}", r.id),
                        format!("{} · screen refresh", r.name),
                    ),
                    (format!("edit {}", r.id), format!("Edit {}", r.name)),
                ]
            }),
        );
        candidates
            .filter(|(name, desc)| fuzzy_matches(input, &format!("{name} {desc}")))
            .map(|(name, description)| Destination {
                route: self.resolve(&name, current).ok(),
                input: name,
                description,
            })
            .collect()
    }
}
