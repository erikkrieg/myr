use super::{Filtering, Sort, TableSession, TableWidget};
use crate::{input::TextInput, interaction::FilterSession, selection::Rows};
use std::collections::BTreeSet;

/// A local table's interaction state, without cells, index, visible order or hit
/// regions. Keep one per inactive visit, or apply it to another compatible view
/// using [`TableWidget::restore_state`]. The application still owns the records.
#[derive(Clone)]
pub struct TableState<Id> {
    query: TextInput,
    sort: Option<Sort>,
    rows: Position<Id>,
    before_filter: Option<(String, Position<Id>)>,
}

#[derive(Clone)]
struct Position<Id> {
    current: Option<Id>,
    anchor: Option<Id>,
    offset: usize,
    marks: BTreeSet<Id>,
}

impl<Id: Ord + Clone> Position<Id> {
    fn save(rows: &Rows<Id>) -> Self {
        Self {
            current: rows.current().cloned(),
            anchor: rows.visual_endpoints().map(|(id, _)| id),
            offset: rows.scroll_metrics().offset,
            marks: rows.marked().clone(),
        }
    }

    fn restore(
        &self,
        session: &TableSession<Id>,
        query: &str,
        sort: Option<Sort>,
        multi_select: bool,
    ) -> Result<Rows<Id>, &'static str> {
        let mut ids = session.picker.matching_ids(query);
        if let Some(choice) = sort.filter(|_| session.table.sorting_enabled()) {
            ids = session.table.sorted_ids(&ids, choice)?;
        }
        let mut rows = Rows::new(ids)?;
        if let Some(id) = &self.current
            && rows.select(id)
            && multi_select
            && let Some(anchor) = &self.anchor
        {
            rows.restore_visual(anchor, id);
        }
        if multi_select {
            for id in &self.marks {
                if session.picker.item(id).is_some() {
                    rows.mark(id.clone());
                }
            }
        }
        rows.restore_offset(self.offset);
        Ok(rows)
    }
}

impl<Id: Ord + Clone> TableWidget<Id> {
    /// Save the local query (including the draft and Escape destination), sort,
    /// cursor, visual range, marks and scroll offset by ID. Application filtering
    /// has its own projection and returns `None`. This excludes temporary controls
    /// such as an open sort menu and pending key sequences.
    pub fn save_state(&self) -> Option<TableState<Id>> {
        let session = &self.session;
        (session.filtering == Filtering::Picker).then(|| TableState {
            query: session.picker.query.clone(),
            sort: session.sort,
            rows: Position::save(self.rows()),
            before_filter: session.filter.as_ref().map(|filter| {
                let (query, rows) = filter.snapshot();
                (query.to_owned(), Position::save(rows))
            }),
        })
    }

    /// Save the current state and release the row order, selection and geometry
    /// of an inactive widget. The shared model stays attached. Restore a state
    /// before using the view again. Application projections are left untouched.
    pub fn take_state(&mut self) -> Option<TableState<Id>> {
        let state = self.save_state()?;
        self.session.picker.rows = Rows::default();
        self.session.picker.query = TextInput::default();
        self.session.filter = None;
        self.clear_controls();
        Some(state)
    }

    /// Rebuild a local view using its current data and settings. Discard missing
    /// IDs, fall back to the first match and leave disabled controls off.
    /// Application filtering or an incompatible sort leaves the widget unchanged.
    pub fn restore_state(&mut self, state: &TableState<Id>) -> Result<(), &'static str> {
        if self.session.filtering != Filtering::Picker {
            return Err("Application filtering requires an explicit visible projection");
        }
        let sort = state.sort.or(self.session.table.default_sort());
        TableSession::validate_sort(sort, &self.session.table)?;
        let options = self.options();
        let restore = |position: &Position<Id>, query: &str| {
            position.restore(&self.session, query, sort, options.multi_select)
        };
        let mut filter = None;
        let mut position = &state.rows;
        let mut query = state.query.clone();
        if options.filtering {
            if let Some((original, saved)) = &state.before_filter {
                let mut draft = FilterSession::new(original, restore(saved, original)?);
                draft.input = query.clone();
                filter = Some(draft);
            }
        } else {
            query = TextInput::default();
            if let Some((_, saved)) = &state.before_filter {
                position = saved;
            }
        }
        let rows = restore(position, query.value())?;
        self.session.picker.rows = rows;
        self.session.picker.query = query;
        self.session.filter = filter;
        self.session.sort = sort;
        self.clear_controls();
        Ok(())
    }
}
