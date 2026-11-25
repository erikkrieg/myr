use super::*;

impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        view::draw(self, frame);
    }
    fn event(&mut self, event: Event) -> bool {
        if let Event::Key(key) = event
            && key.code == myr::crossterm::event::KeyCode::Char('c')
            && key
                .modifiers
                .contains(myr::crossterm::event::KeyModifiers::CONTROL)
        {
            self.quit = true;
            return true;
        }
        if let Event::Mouse(mouse) = event
            && let Some(Overlay::Logs(view)) = &mut self.overlay
            && let Some(amount) = myr::scroll::wheel_delta(mouse)
        {
            return view.scroll(amount);
        }
        let context = match &self.overlay {
            Some(Overlay::Logs(view)) => Context {
                pane: DIALOG,
                kind: Kind::Preview,
                mode: view.mode(),
            },
            Some(Overlay::Commands(_)) => Context {
                pane: DIALOG,
                kind: Kind::Input,
                mode: Mode::Command,
            },
            Some(Overlay::Choices { dialog, .. }) => dialog.context(),
            None => self.focus.context(),
        };
        if let Event::Paste(text) = &event {
            match &mut self.overlay {
                Some(Overlay::Commands(dialog)) => dialog.paste(
                    text,
                    &Catalog(&self.cache),
                    self.router.current().route(),
                    self.theme,
                ),
                Some(Overlay::Choices { dialog, .. }) => dialog.paste(text),
                Some(Overlay::Logs(view)) => view.paste(text),
                None if self.filter.is_some() => {
                    let filter = self.filter.as_mut().unwrap();
                    filter.input.insert(text);
                    self.list.query = filter.input.clone();
                    self.list.refresh();
                }
                None => {
                    if context.mode == Mode::Insert
                        && let Page::Edit {
                            form,
                            saving: false,
                            ..
                        } = &mut self.router.current_mut().state
                    {
                        form.insert(context.pane, text);
                    }
                }
            }
            return true;
        }
        let Event::Key(key) = event else {
            return matches!(event, Event::Resize(..));
        };
        let dispatch = self.keys.feed(&self.keymap, context, key, Instant::now());
        if let Some(Overlay::Commands(dialog)) = &mut self.overlay {
            match dialog.key(
                key,
                &Catalog(&self.cache),
                self.router.current().route(),
                self.theme,
            ) {
                CommandResult::Close => self.overlay = None,
                CommandResult::Action(action) => {
                    self.overlay = None;
                    self.command_action(action);
                }
                CommandResult::Destination(route) => {
                    self.overlay = None;
                    self.navigate(route);
                }
                CommandResult::Invocation(_, _) => {
                    dialog.set_error("This command does not accept arguments")
                }
                CommandResult::None => {}
            }
        } else if let Some(Overlay::Logs(view)) = &mut self.overlay {
            match dispatch {
                Dispatch::Action(Action::Escape | Action::Parent, _)
                    if view.mode() == Mode::Normal =>
                {
                    self.overlay = None
                }
                Dispatch::Action(Action::Commands, _) => self.action(Action::Commands),
                Dispatch::Action(action, _) => {
                    view.action(action);
                }
                Dispatch::Text(key) => view.text(key),
                _ => (),
            }
        } else if let Some(Overlay::Choices { dialog, .. }) = &mut self.overlay {
            let result = match dispatch {
                Dispatch::Text(k) => {
                    dialog.text(k);
                    ChoiceResult::None
                }
                Dispatch::Action(a, _) => dialog.action(a),
                _ => ChoiceResult::None,
            };
            match result {
                ChoiceResult::Close => self.overlay = None,
                ChoiceResult::Accept(id) => {
                    let Some(Overlay::Choices { purpose, .. }) = self.overlay.take() else {
                        unreachable!()
                    };
                    match purpose {
                        ChoicePurpose::History(visits) => {
                            if let Some(visit) = visits.get(id)
                                && *visit != self.router.current_id()
                            {
                                self.cancel_reads();
                                self.router.jump(*visit);
                                self.restore_focus();
                                self.start_reads(RefreshTarget::Screen);
                            }
                        }
                        ChoicePurpose::Discard if id == 1 => {
                            if let Some(record) = self
                                .router
                                .current()
                                .state
                                .record()
                                .and_then(|r| self.cache.get(&r.id))
                                .cloned()
                            {
                                self.router.current_mut().state = Page::edit(record);
                                self.message = "Draft discarded".into();
                                self.restore_focus();
                            }
                        }
                        _ => {}
                    }
                }
                ChoiceResult::None => {}
            }
        } else if let Some(filter) = &mut self.filter {
            match dispatch {
                Dispatch::Action(Action::Escape, _) => {
                    let (query, rows) = self.filter.take().unwrap().cancel();
                    self.list.query = TextInput::new(query);
                    self.list.rows = rows;
                    self.focus.set_mode(Mode::Normal);
                }
                Dispatch::Action(Action::Accept, _) => {
                    self.filter.take();
                    self.focus.set_mode(Mode::Normal);
                }
                Dispatch::Text(key) => {
                    filter.input.edit(key);
                    self.list.query = filter.input.clone();
                    self.list.refresh();
                }
                _ => {}
            }
        } else {
            match dispatch {
                Dispatch::Action(action, _) => self.action(action),
                Dispatch::Text(key) => {
                    if let Page::Edit {
                        form,
                        saving: false,
                        ..
                    } = &mut self.router.current_mut().state
                    {
                        form.edit(context.pane, key);
                    }
                }
                _ => {}
            }
        }
        true
    }
    fn tick(&mut self, now: Instant) -> bool {
        let changed = self.replies();
        let loading = matches!(&self.router.current().state, Page::Record { data, context, .. } if data.loading() || context.loading());
        if loading
            && now.saturating_duration_since(self.animation_tick) >= LoadingIndicator::INTERVAL
        {
            self.animation_tick = now;
            true
        } else {
            changed
        }
    }
    fn finished(&self) -> bool {
        self.quit
    }
}
