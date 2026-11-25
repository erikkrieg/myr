use super::*;

impl Playground {
    pub(super) fn open_sort(&mut self) {
        let origin = if matches!(self.router.current().state.screen, Screen::Examples) {
            TABLE
        } else {
            self.context().pane
        };
        let Some(table) = self.table_for(origin) else {
            return;
        };
        let choices = table.sort_choices();
        let active = match self.router.current().state.screen {
            Screen::Examples => self.state.sort,
            Screen::Record { sort, .. } => sort,
            Screen::Edit(_) => return,
        };
        let table = Table::new(
            vec![
                Column::content("Column", |o: &&myr::table::SortChoice| {
                    self.theme.line(&o.column_name, Role::Text)
                })
                .unsortable(),
                Column::content("Arrow", |o: &&myr::table::SortChoice| {
                    self.theme.line(o.sort.direction.symbol(), Role::Text)
                })
                .unsortable(),
                Column::content("Direction", |o: &&myr::table::SortChoice| {
                    self.theme.line(o.sort.direction.label(), Role::Muted)
                })
                .unsortable(),
            ],
            choices.iter().enumerate().collect(),
            None,
        )
        .unwrap()
        .without_header();
        let mut picker = Picker::new(
            choices
                .iter()
                .enumerate()
                .map(|(id, choice)| Item::new(id, &choice.label, ""))
                .collect(),
        )
        .unwrap();
        if let Some(index) = choices.iter().position(|choice| choice.sort == active) {
            picker.rows.select(&index);
        }
        self.router
            .current_mut()
            .state
            .focus
            .push(
                vec![Target::new(SORT_OPTIONS, Kind::List)],
                SORT_OPTIONS,
                Mode::Normal,
            )
            .unwrap();
        self.overlays.push(Overlay::Sort {
            picker: Box::new(picker),
            table,
            choices,
            origin,
        });
        self.keys.reset();
    }

    pub(super) fn table_for(&self, pane: PaneId) -> Option<&Table<usize>> {
        match (&self.router.current().state.screen, pane) {
            (Screen::Examples, TABLE) => Some(&self.state.table),
            (Screen::Record { table, .. }, RELATED) => Some(table),
            _ => None,
        }
    }
    pub(super) fn sort_table(&mut self, pane: PaneId, sort: Sort) {
        match (&mut self.router.current_mut().state.screen, pane) {
            (Screen::Examples, TABLE) => {
                self.state.table.sort(&mut self.state.rows, sort).unwrap();
                self.state.sort = sort;
            }
            (
                Screen::Record {
                    table,
                    related,
                    sort: active,
                    ..
                },
                RELATED,
            ) => {
                table.sort(related, sort).unwrap();
                *active = sort;
            }
            _ => {}
        }
    }
}
