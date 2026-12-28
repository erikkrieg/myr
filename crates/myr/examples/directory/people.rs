use myr::{
    button::Button,
    focus::PaneId,
    form::{Field, Form, FormSession},
    picker::Item,
    table::{Column, Table, TableWidget},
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
        let mut items = Vec::new();
        let mut notes = BTreeMap::new();
        for (id, name, team, note) in [
            (17, "Ada", "platform", "Review the release"),
            (42, "Bo", "design", "Check the icons"),
            (83, "Cy", "design", "Bring the sketches"),
        ] {
            rows.push((id, (name, team)));
            items.push(Item::new(id, name, "").search_terms(team));
            let form = Form::new(vec![Field::new(NOTE, format!("Note for {name}"), note)])?
                .with_submit(Button::new(APPLY, "apply", 'a')?)?;
            notes.insert(id, FormSession::new(form, APPLY, 'a')?.with_host_commands());
        }

        let columns = vec![
            Column::text("Name", |row: &(&str, &str)| row.0.to_owned().into()).unsortable(),
            Column::text("Team", |row: &(&str, &str)| row.1.to_owned().into()).unsortable(),
        ];
        let table = Table::new(columns, rows, None)?;
        let table = TableWidget::from_items(table, items)?;
        Ok(Self { table, notes })
    }

    pub fn current_note(&mut self) -> Option<&mut FormSession> {
        self.notes.get_mut(self.table.rows().current()?)
    }
}
