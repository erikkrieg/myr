use super::*;
use myr::interaction::CommandChoice;

impl Playground {
    pub(super) fn refresh_command_input(&mut self) -> bool {
        let catalog = DemoCatalog {
            active: self.example,
            records: &self.state.records,
            other_records: &self.other_state.records,
            theme: self.theme,
        };
        let Some(Overlay::Picker {
            picker,
            table,
            commands: Some(menu),
            ..
        }) = self.overlays.last_mut()
        else {
            return false;
        };
        let (next, next_table) = menu.refresh(
            &picker.query,
            &catalog,
            self.router.current().route(),
            self.theme,
        );
        **picker = next;
        *table = next_table;
        true
    }
    fn fill_destination(&mut self, input: String) {
        if let Some(Overlay::Picker { picker, .. }) = self.overlays.last_mut() {
            picker.query.set(format!("go {input}"));
        }
        self.router.current_mut().state.focus.focus(PROMPT);
        self.router
            .current_mut()
            .state
            .focus
            .set_mode(Mode::Command);
        self.refresh_command_input();
    }
    pub(super) fn complete_destination(&mut self) -> bool {
        let Some(Overlay::Picker {
            picker,
            commands: Some(menu),
            ..
        }) = self.overlays.last()
        else {
            return false;
        };
        if menu.destination_arguments(picker.query.value()).is_none()
            && !matches!(picker.query.value().trim(), "go" | "goto")
        {
            return false;
        }
        let choice = picker
            .rows
            .current()
            .and_then(|id| menu.choices.get(*id))
            .cloned();
        match choice {
            Some(CommandChoice::Destination(d)) => self.fill_destination(d.input),
            Some(CommandChoice::Action(Action::Custom("goto"))) => {
                self.fill_destination(String::new())
            }
            _ => {}
        }
        true
    }
    fn destination_error(&mut self, error: String) {
        if let Some(Overlay::Picker {
            commands: Some(menu),
            ..
        }) = self.overlays.last_mut()
        {
            menu.error = Some(error);
        }
    }
    fn open_destination(&mut self, route: DemoRoute) {
        if self.overlays.len() > 1 {
            self.destination_error("Close the floating pane before navigating".into());
        } else {
            self.close();
            self.visit_route(route);
        }
    }
    pub(super) fn accept_command(&mut self) -> bool {
        let Some(Overlay::Picker {
            picker,
            commands: Some(menu),
            ..
        }) = self.overlays.last()
        else {
            return false;
        };
        let query = picker.query.value().to_owned();
        let choice = picker
            .rows
            .current()
            .and_then(|id| menu.choices.get(*id))
            .cloned();
        match choice {
            Some(CommandChoice::Action(Action::Custom("goto"))) => {
                self.fill_destination(String::new())
            }
            Some(CommandChoice::Action(Action::Custom("history"))) if self.overlays.len() > 1 => {
                self.destination_error("Close the floating pane before opening history".into());
            }
            Some(CommandChoice::Action(action)) => {
                self.close();
                self.action(action, None);
            }
            Some(CommandChoice::Destination(destination)) if destination.route.is_none() => {
                self.fill_destination(destination.input)
            }
            Some(CommandChoice::Destination(destination)) => {
                self.open_destination(
                    destination
                        .route
                        .expect("Concrete destination checked above"),
                );
            }
            None => {
                if let Some(input) = menu.destination_arguments(&query) {
                    match self.catalog().resolve(input, self.router.current().route()) {
                        Ok(route) => self.open_destination(route),
                        Err(error) => self.destination_error(error),
                    }
                }
            }
        }
        true
    }
}
