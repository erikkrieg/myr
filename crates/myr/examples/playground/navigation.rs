use super::*;
use myr::table::Direction as SortDirection;

pub(super) enum Screen {
    Examples,
    Edit(Box<EditSession>),
    Record {
        id: usize,
        scroll: ScrollState,
        related: Box<Rows<usize>>,
        candidates: Vec<usize>,
        query: String,
        table: Box<Table<usize>>,
        sort: Sort,
    },
}
pub(super) struct Page {
    pub screen: Screen,
    pub focus: Focus,
}
impl Page {
    pub fn records() -> Self {
        Self {
            screen: Screen::Examples,
            focus: Focus::new(
                vec![
                    Target::new(TABLE, Kind::Rows),
                    Target::new(PREVIEW, Kind::Preview),
                    Target::new(CHART, Kind::Display),
                ],
                TABLE,
            )
            .unwrap(),
        }
    }
    pub fn record(id: usize, records: &[Record], theme: Theme) -> Self {
        let related: Vec<_> = records
            .iter()
            .filter(|r| r.kind == records[id].kind && r.id != id)
            .take(6)
            .collect();
        let candidates = related.iter().map(|r| r.id).collect::<Vec<_>>();
        let table = Box::new(related_table(&candidates, records, theme));
        let mut related = Rows::new(candidates.clone()).unwrap();
        let sort = table.default_sort().unwrap();
        table.sort(&mut related, sort).unwrap();
        related.move_cursor(Motion::First);
        let first = if related.ids().is_empty() {
            DETAILS
        } else {
            RELATED
        };
        Self {
            screen: Screen::Record {
                id,
                scroll: ScrollState::default(),
                related: Box::new(related),
                candidates,
                query: String::new(),
                table,
                sort,
            },
            focus: Focus::new(
                vec![
                    Target::new(DETAILS, Kind::Preview),
                    Target::new(RELATED, Kind::List),
                ],
                first,
            )
            .unwrap(),
        }
    }
}

fn related_table(candidates: &[usize], records: &[Record], theme: Theme) -> Table<usize> {
    Table::new(
        vec![
            Column::text("Name", |r: &&Record| theme.line(&r.name, Role::Text))
                .sort_by(|r| r.name.to_lowercase())
                .default_sort(SortDirection::Ascending),
            Column::value("Pages", |r: &&Record| {
                theme.line(r.pages.to_string(), Role::Strong)
            })
            .sort_by(|r| r.pages),
        ],
        candidates.iter().map(|id| (*id, &records[*id])).collect(),
        None,
    )
    .unwrap()
}

impl Page {
    pub fn refresh_records(&mut self, records: &[Record], theme: Theme) {
        if let Screen::Record {
            candidates,
            query,
            related,
            table,
            sort,
            ..
        } = &mut self.screen
        {
            **table = related_table(candidates, records, theme);
            related
                .set_visible(
                    candidates
                        .iter()
                        .filter(|id| fuzzy_matches(query, &records[**id].name))
                        .copied()
                        .collect(),
                )
                .unwrap();
            table.sort(related, *sort).unwrap();
        }
    }
}

impl Playground {
    pub(super) fn record_id(&self) -> Option<usize> {
        if let Some(Overlay::Record { id, .. }) = self.overlays.last() {
            return Some(*id);
        }
        match self.router.current().state.screen {
            Screen::Examples => self.state.rows.current().copied(),
            Screen::Edit(ref edit) => Some(edit.id),
            Screen::Record { id, .. } => Some(id),
        }
    }
    pub(super) fn visit_record(&mut self, id: usize) {
        self.visit_route(DemoRoute::Record {
            example: self.example,
            id,
        });
    }
    pub(super) fn floating_record(&mut self) {
        let Some(id) = self.record_id() else {
            return;
        };
        self.router
            .current_mut()
            .state
            .focus
            .push(
                vec![Target::new(FLOATING_RECORD, Kind::Preview)],
                FLOATING_RECORD,
                Mode::Normal,
            )
            .unwrap();
        self.overlays.push(Overlay::Record {
            id,
            scroll: ScrollState::default(),
        });
        self.keys.reset();
    }
    pub(super) fn visit_example(&mut self, example: ExampleMode) {
        self.visit_route(DemoRoute::Root(example));
    }
    pub(super) fn restore_example_context(&mut self) {
        let example = self.router.current().route().example();
        if example != self.example {
            std::mem::swap(&mut self.state, &mut self.other_state);
            self.example = example;
            self.rebuild();
        }
        self.row_activation.cancel();
        self.keys.reset();
        self.hints_visible = false;
    }
    pub(super) fn parent(&mut self) {
        if !self.overlays.is_empty() {
            self.escape();
            return;
        }
        if matches!(self.router.current().state.screen, Screen::Edit(_)) {
            self.request_close_edit();
            return;
        }
        self.visit_parent();
    }
    pub(super) fn back(&mut self) {
        if self.overlays.is_empty() && self.router.back() {
            self.restore_example_context();
        }
    }
    pub(super) fn forward(&mut self) {
        if !self.overlays.is_empty() {
            return;
        }
        if self.router.forward() {
            self.restore_example_context();
        }
    }
}

impl Playground {
    pub(super) fn begin_filter(&mut self) {
        let (query, position) =
            if let Some(Overlay::Sort { picker, .. } | Overlay::History { picker, .. }) =
                self.overlays.last()
            {
                (
                    picker.query.value().to_owned(),
                    FilterPosition::Rows(picker.rows.clone()),
                )
            } else if let Some(Overlay::Help(help)) = self.overlays.last() {
                (
                    help.query().to_owned(),
                    FilterPosition::Scroll(help.offset()),
                )
            } else {
                let (query, rows) = match &self.router.current().state.screen {
                    Screen::Examples => (&self.state.query, &self.state.rows),
                    Screen::Edit(_) => return,
                    Screen::Record { query, related, .. } => (query, related.as_ref()),
                };
                (query.clone(), FilterPosition::Rows(rows.clone()))
            };
        self.filter = Some(FilterDraft {
            area: Rect::default(),
            origin: self.context().pane,
            session: FilterSession::new(query, position),
        });
        self.router.current_mut().state.focus.set_mode(Mode::Filter);
    }
    pub(super) fn apply_filter(&mut self, value: String) {
        if let Some(Overlay::Sort { picker, .. } | Overlay::History { picker, .. }) =
            self.overlays.last_mut()
        {
            picker.query = TextInput::new(value);
            picker.refresh();
            return;
        }
        if let Some(Overlay::Help(help)) = self.overlays.last_mut() {
            help.set_query(value);
            return;
        }
        match &mut self.router.current_mut().state.screen {
            Screen::Edit(_) => {}
            Screen::Examples => {
                self.state.query = value;
                self.rebuild();
            }
            Screen::Record {
                query,
                related,
                candidates,
                table,
                sort,
                ..
            } => {
                *query = value;
                related
                    .set_visible(
                        candidates
                            .iter()
                            .filter(|id| fuzzy_matches(query, &self.state.records[**id].name))
                            .copied()
                            .collect(),
                    )
                    .unwrap();
                table.sort(related, *sort).unwrap();
            }
        }
    }
    pub(super) fn restore_filter(&mut self, filter: FilterDraft) {
        let (query, position) = filter.session.cancel();
        self.apply_filter(query);
        match position {
            FilterPosition::Scroll(offset) => {
                if let Some(Overlay::Help(help)) = self.overlays.last_mut() {
                    help.restore_offset(offset);
                }
            }
            FilterPosition::Rows(rows) => {
                if let Some(Overlay::Sort { picker, .. } | Overlay::History { picker, .. }) =
                    self.overlays.last_mut()
                {
                    picker.rows = rows;
                } else {
                    match &mut self.router.current_mut().state.screen {
                        Screen::Edit(_) => {}
                        Screen::Examples => self.state.rows = rows,
                        Screen::Record { related, .. } => **related = rows,
                    }
                }
            }
        }
    }
}
