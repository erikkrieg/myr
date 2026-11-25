use super::*;

impl Playground {
    pub(super) fn open_history(&mut self) {
        if !self.overlays.is_empty() {
            return;
        }
        let myr::interaction::HistoryChoices {
            picker,
            table,
            entries,
        } = myr::interaction::history_choices(&self.router, &self.catalog(), self.theme, |route| {
            match route {
                DemoRoute::Root(_) => String::new(),
                DemoRoute::Record { example, id } | DemoRoute::Edit { example, id, .. } => {
                    format!("{} · record {}", example.title(), id + 1)
                }
            }
        });
        self.router
            .current_mut()
            .state
            .focus
            .push(
                vec![Target::new(HISTORY, Kind::List)],
                HISTORY,
                Mode::Normal,
            )
            .unwrap();
        self.overlays.push(Overlay::History {
            picker: Box::new(picker),
            table,
            entries,
        });
        self.keys.reset();
    }

    pub(super) fn accept_history(&mut self) {
        let Some(Overlay::History {
            picker, entries, ..
        }) = self.overlays.last()
        else {
            return;
        };
        let Some(id) = picker
            .rows
            .current()
            .and_then(|index| entries.get(*index))
            .copied()
        else {
            return;
        };
        self.close();
        if self.router.jump(id) {
            self.restore_example_context();
        }
    }
}
