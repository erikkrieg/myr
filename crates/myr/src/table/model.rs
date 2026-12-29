#[cfg(test)]
mod tests;

use super::{Column, Table, TableSession, TableWidget};
use crate::picker::{Index, Item, Picker};
use std::sync::Arc;

/// A reusable projection of application records into display cells, sort ranks
/// and searchable items. Each [widget](Self::widget) has its own interaction state.
/// The records themselves stay with the application.
///
/// ```
/// use myr::{picker::Item, table::{Column, TableModel}};
///
/// let cities = [(1, "Lima"), (2, "Oslo")];
/// let model = TableModel::new(
///     vec![Column::text("City", |city: &&str| (*city).into()).unsortable()],
///     cities.into_iter().map(|(id, city)| (Item::new(id, city, ""), city)),
/// )?;
/// let mut left = model.widget();
/// let mut right = model.widget();
/// left.rows_mut().select(&2);
/// assert_eq!(right.rows().current(), Some(&1));
///
/// // A host can also share the selected ID across screens.
/// let selected = *left.rows().current().unwrap();
/// assert!(right.rows_mut().select(&selected));
/// # Ok::<(), &'static str>(())
/// ```
#[derive(Clone, Debug)]
pub struct TableModel<Id: Ord> {
    table: Table<Id>,
    index: Arc<Index<Id>>,
}

impl<Id: Ord + Clone> TableModel<Id> {
    /// Pair each record with its searchable item. The item's ID also keys its
    /// cells. Records may borrow host data and are released after formatting.
    /// Duplicate IDs or invalid [columns](Table::new) return an error.
    pub fn new<R>(
        columns: Vec<Column<'_, R>>,
        records: impl IntoIterator<Item = (Item<Id>, R)>,
    ) -> Result<Self, &'static str> {
        let (items, rows) = records
            .into_iter()
            .map(|(item, record)| {
                let id = item.id.clone();
                (item, (id, record))
            })
            .unzip();
        let table = Table::new(columns, rows, None)?;
        Ok(Self {
            table,
            index: Index::new(items)?,
        })
    }

    /// Use a preformatted table for custom layouts, totals or a searchable
    /// subset. Every item ID must be unique and present in the table.
    pub fn from_items(table: Table<Id>, items: Vec<Item<Id>>) -> Result<Self, &'static str> {
        if !TableSession::contains_rows(&table, items.iter().map(|item| &item.id)) {
            return Err("Picker rows must belong to the table");
        }
        Ok(Self {
            table,
            index: Index::new(items)?,
        })
    }

    /// Hide column titles and their separator in projections used as lists.
    pub fn without_header(mut self) -> Self {
        self.table = self.table.without_header();
        self
    }

    /// Access the formatted table. Clone it to use the same cells with a
    /// different search subset or column presentation.
    pub fn table(&self) -> &Table<Id> {
        &self.table
    }

    /// Start a fresh local view at the first row in the default sort order.
    pub fn widget(&self) -> TableWidget<Id> {
        let (picker, table) = self.parts();
        TableWidget::new(TableSession::new(table, picker).expect("Validated model rows and sort"))
    }

    pub(crate) fn parts(&self) -> (Picker<Id>, Table<Id>) {
        (
            Picker::from_index(self.index.clone()).all(),
            self.table.clone(),
        )
    }
}

impl<Id: Ord + Clone> TableWidget<Id> {
    /// Switch to a new model, preserving the local query, sort, cursor, marks,
    /// visual endpoints and filter cancellation state for surviving IDs.
    /// An incompatible sort or application-managed projection leaves the view unchanged.
    pub fn replace_model(&mut self, model: &TableModel<Id>) -> Result<(), &'static str> {
        self.refresh_with(|session| {
            session.update_index(
                Some(model.table.clone()),
                Some(Picker::from_index(model.index.clone())),
            )
        })
    }
}
