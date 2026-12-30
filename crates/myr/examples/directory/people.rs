use myr::{
    Widget,
    button::Button,
    focus::PaneId,
    form::{Field, Form, FormSession},
    picker::Item,
    table::{Column, TableModel, TableOptions, TableWidget},
};
use std::collections::BTreeMap;

pub const NOTE: PaneId = PaneId("note");
const APPLY: PaneId = PaneId("apply");

pub(super) struct Directory {
    pub table: TableWidget<u32>,
    notes: BTreeMap<u32, FormSession>,
}

impl Directory {
    pub fn new() -> Result<Self, String> {
        let mut rows = Vec::new();
        let mut notes = BTreeMap::new();
        for (id, name, team, note) in [
            (17, "Ada", "platform", "Review the release"),
            (42, "Bo", "design", "Check the icons"),
            (83, "Cy", "design", "Bring the sketches"),
        ] {
            rows.push((Item::new(id, name, "").search_terms(team), (name, team)));
            let form = Form::new(vec![Field::new(NOTE, format!("Note for {name}"), note)])?
                .with_submit(Button::new(APPLY, "apply", 'a')?)?;
            notes.insert(id, FormSession::new(form, APPLY, 'a')?.with_host_commands());
        }

        let columns = vec![
            Column::text("Name", |row: &(&str, &str)| row.0.to_owned().into()).unsortable(),
            Column::text("Team", |row: &(&str, &str)| row.1.to_owned().into()).unsortable(),
        ];
        let mut table = TableModel::new(columns, rows)?.widget();
        table.configure(&TableOptions {
            activate: true,
            sorting: false,
            ..Default::default()
        });
        Ok(Self { table, notes })
    }

    pub fn current_note(&mut self) -> Option<&mut FormSession> {
        self.notes.get_mut(self.table.rows().current()?)
    }
}
