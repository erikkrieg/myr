use super::*;

impl App {
    fn available(&self, action: Action) -> bool {
        match action {
            Action::Custom("save" | "discard" | "failSave") => {
                matches!(self.router.current().state, Page::Edit { .. })
            }
            Action::Refresh(_) | Action::Custom("refresh" | "cancelLoad") => {
                matches!(self.router.current().state, Page::Record { .. })
            }
            Action::Custom("edit" | "externalChange") => {
                self.router.current().state.record().is_some()
            }
            Action::Up
            | Action::Down
            | Action::First
            | Action::Last
            | Action::HalfUp
            | Action::HalfDown
            | Action::Filter => matches!(self.router.current().state, Page::List),
            _ => true,
        }
    }
    fn commands(&mut self) {
        let mut entries = vec![
            Command::go("Open a destination"),
            Command::new(
                "logs",
                "Inspect background diagnostics",
                Action::Custom("logs"),
            ),
            Command::new(
                "history",
                "Restore a retained visit",
                Action::Custom("history"),
            )
            .aliases(&["h"]),
            Command::new(
                "save",
                "Save draft in the background",
                Action::Custom("save"),
            )
            .aliases(&["w"]),
            Command::new(
                "discard",
                "Discard the current draft after confirmation",
                Action::Custom("discard"),
            ),
            Command::new(
                "cancelLoad",
                "Cancel a pending read, not a dispatched save",
                Action::Custom("cancelLoad"),
            ),
            Command::new(
                "failSave",
                "Make the next save fail; retry keeps the draft",
                Action::Custom("failSave"),
            ),
            Command::new(
                "externalChange",
                "Simulate another writer for conflict testing",
                Action::Custom("externalChange"),
            ),
            Command::new(
                "quit",
                "Quit when no drafts or saves are pending",
                Action::Custom("quit"),
            ),
        ];
        if matches!(self.router.current().state, Page::Record { .. }) {
            entries.push(Command::refresh(
                self.router
                    .current()
                    .route()
                    .commands()
                    .target(self.focus.context().pane),
            ));
        }
        entries.retain(|entry| self.available(entry.action));
        let commands = Commands::new(entries).unwrap();
        self.overlay = Some(Overlay::Commands(Box::new(CommandDialog::new(
            commands,
            &Catalog(&self.cache),
            self.router.current().route(),
            self.theme,
        ))));
        self.keys.reset();
    }
    pub(super) fn command_action(&mut self, action: Action) {
        match action {
            Action::Custom("logs") => {
                self.overlay = Some(Overlay::Logs(Box::new(
                    LogView::new(self.diagnostics.clone())
                        .with_source("Memory only · synthetic example"),
                )));
            }
            Action::Custom("history") => {
                let choices =
                    history_choices(&self.router, &Catalog(&self.cache), self.theme, |r| {
                        r.history_context()
                    });
                self.overlay = Some(Overlay::Choices {
                    dialog: Box::new(ChoiceDialog::new(
                        DIALOG,
                        "History · newest first",
                        choices.picker,
                        choices.table,
                    )),
                    purpose: ChoicePurpose::History(choices.entries),
                });
            }
            Action::Custom("discard") => {
                if matches!(
                    &self.router.current().state,
                    Page::Edit {
                        saving: Some(_),
                        ..
                    }
                ) {
                    self.message = "Save already dispatched; wait for its result".into();
                    return;
                }
                let items = vec![
                    Item::new(0, "Keep editing", ""),
                    Item::new(1, "Discard draft", ""),
                ];
                let table = Table::new(
                    vec![
                        Column::text("Choice", |i: &&Item<usize>| {
                            self.theme.line(&i.label, Role::Text)
                        })
                        .unsortable(),
                    ],
                    items.iter().map(|i| (i.id, i)).collect(),
                    None,
                )
                .unwrap()
                .without_header();
                self.overlay = Some(Overlay::Choices {
                    dialog: Box::new(ChoiceDialog::new(
                        DIALOG,
                        "Discard changes?",
                        Picker::new(items).unwrap(),
                        table,
                    )),
                    purpose: ChoicePurpose::Discard,
                });
            }
            Action::Custom("failSave") => {
                self.fail_save = true;
                self.message = "Next save will fail once".into();
            }
            Action::Custom("externalChange") => {
                if let Some(r) = self.router.current().state.record() {
                    let _ = self.worker.send.send(Job::Change(r.id));
                }
            }
            action => self.action(action),
        }
    }
    pub(super) fn action(&mut self, action: Action) {
        let editing = self.focus.context().pane;
        match action {
            Action::Commands => self.commands(),
            Action::Help => self.show_help(),
            Action::Custom("cancelLoad") => {
                if let Page::Record { data, context, .. } = &mut self.router.current_mut().state {
                    if self.focus.context().pane == LIST {
                        data.cancel();
                    } else {
                        context.cancel();
                    }
                }
                self.message = "Pane read cancelled; other panes keep loading".into();
            }
            Action::Custom("quit") => {
                if self.writes.pending().is_some() {
                    return;
                }
                if self.router.history().any(|h| h.screen.state.protected()) {
                    self.message = "Save or discard retained drafts before quitting".into();
                } else {
                    self.quit = true;
                }
            }
            Action::Custom("refresh") => self.start_reads(
                self.router
                    .current()
                    .route()
                    .commands()
                    .target(self.focus.context().pane),
            ),
            Action::Refresh(target) => self.start_reads(target),
            Action::Parent => self.parent(),
            Action::Custom("save") => self.save(),
            Action::Custom("edit") => {
                if let Some(r) = self.router.current().state.record() {
                    self.navigate(Route::Edit(r.id, self.router.current().route().commands()));
                }
            }
            Action::Accept if matches!(self.router.current().state, Page::List) => {
                if let Some(id) = self.list.rows.current() {
                    self.navigate(Route::Record(*id, LoadCommands::Pane));
                }
            }
            Action::Accept if editing == SAVE => self.save(),
            Action::Accept | Action::Insert => {
                if let Page::Edit {
                    form, saving: None, ..
                } = &mut self.router.current_mut().state
                {
                    if self.focus.context().mode == Mode::Insert {
                        form.accept(editing);
                        self.focus.set_mode(Mode::Normal);
                    } else {
                        form.begin_edit(editing);
                        self.focus.set_mode(Mode::Insert);
                    }
                }
            }
            Action::Escape => {
                if self.focus.context().mode == Mode::Insert {
                    self.focus.set_mode(Mode::Normal);
                }
            }
            Action::NextField
            | Action::PreviousField
            | Action::FocusNext
            | Action::FocusPrevious => {
                if let Page::Edit { form, .. } = &self.router.current().state
                    && let Some(id) = form.adjacent_field(
                        editing,
                        matches!(action, Action::PreviousField | Action::FocusPrevious),
                    )
                {
                    self.focus.focus(id);
                } else {
                    self.focus.cycle(matches!(
                        action,
                        Action::PreviousField | Action::FocusPrevious
                    ));
                }
            }
            Action::PaneMode => {
                self.focus.set_mode(Mode::Pane);
            }
            Action::NormalMode => {
                self.focus.set_mode(Mode::Normal);
            }
            Action::FocusLeft => self.focus.move_to(myr::focus::Direction::Left),
            Action::FocusRight => self.focus.move_to(myr::focus::Direction::Right),
            Action::FocusUp => self.focus.move_to(myr::focus::Direction::Up),
            Action::FocusDown => self.focus.move_to(myr::focus::Direction::Down),
            Action::Down => self.list.rows.move_cursor(Motion::Down(1)),
            Action::Up => self.list.rows.move_cursor(Motion::Up(1)),
            Action::First => self.list.rows.move_cursor(Motion::First),
            Action::Last => self.list.rows.move_cursor(Motion::Last),
            Action::HalfDown => self
                .list
                .rows
                .move_cursor(Motion::Down(self.list.rows.scroll_metrics().visible / 2)),
            Action::HalfUp => self
                .list
                .rows
                .move_cursor(Motion::Up(self.list.rows.scroll_metrics().visible / 2)),
            Action::Filter if matches!(self.router.current().state, Page::List) => {
                self.filter = Some(FilterSession::new(
                    self.list.query.value(),
                    self.list.rows.clone(),
                ));
                self.focus.set_mode(Mode::Filter);
            }
            _ => {}
        }
    }
    fn show_help(&mut self) {
        let bindings: Vec<_> = self
            .keymap
            .active(self.focus.context())
            .filter(|b| self.available(b.action))
            .collect();
        let items = bindings
            .iter()
            .enumerate()
            .map(|(i, b)| Item::new(i, b.label.as_ref(), "").search_terms(b.key_label()))
            .collect();
        let table = Table::new(
            vec![
                Column::content("Key", |b: &&Binding| {
                    self.theme.line(b.key_label(), Role::Keybind)
                })
                .unsortable(),
                Column::text("Action", |b: &&Binding| {
                    self.theme.line(b.label.as_ref(), Role::Text)
                })
                .unsortable(),
            ],
            bindings.iter().copied().enumerate().collect(),
            None,
        )
        .unwrap()
        .without_header();
        self.overlay = Some(Overlay::Choices {
            dialog: Box::new(ChoiceDialog::new(
                DIALOG,
                "Keybindings",
                Picker::new(items).unwrap(),
                table,
            )),
            purpose: ChoicePurpose::Help,
        });
    }
}
