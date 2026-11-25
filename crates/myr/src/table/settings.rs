use super::{Direction, Table};
use crate::{
    input_area::{InputPlacement, InputPresentation, InputScope, OverlayStyle},
    layout::{Error, Options, Setting, WidgetSettings},
};

#[derive(Clone, Debug)]
pub struct ColumnInfo {
    pub name: String,
    pub sortable: bool,
}

/// An opt-in settings contract for hosts that expose table projection and sorting.
#[derive(Clone, Debug)]
pub struct TableSettings {
    pub filter_enabled: Setting<bool>,
    pub filter_location: Setting<InputScope>,
    pub input: Setting<InputPresentation>,
    pub columns: Setting<Vec<String>>,
    pub sort_location: Setting<InputScope>,
    pub sort_enabled: Setting<bool>,
    pub sort_column: Setting<String>,
    pub sort_direction: Setting<Direction>,
}
impl TableSettings {
    pub fn filter_placement(&self) -> InputPlacement {
        InputPlacement {
            scope: self.filter_location.value,
            presentation: self.input.value,
        }
    }
    pub fn sort_placement(&self) -> InputPlacement {
        InputPlacement {
            scope: self.sort_location.value,
            presentation: self.input.value,
        }
    }
    pub fn table_sort(&self) -> Option<super::Sort> {
        if !self.sort_enabled.value {
            return None;
        }
        Some(super::Sort {
            column: self
                .columns
                .value
                .iter()
                .position(|c| *c == self.sort_column.value)?,
            direction: self.sort_direction.value,
        })
    }
    fn decode(values: &Options, filtering: bool, available: &[ColumnInfo]) -> Result<Self, Error> {
        let names: std::collections::BTreeSet<_> =
            available.iter().map(|c| c.name.as_str()).collect();
        if names.contains("") || names.len() != available.len() {
            return Err(values.error("Configured table columns need nonempty, unique names"));
        }
        values.only(&["filter", "input", "columns", "sort"])?;
        let filter = values.get("filter")?;
        filter.only(&["enable", "location"])?;
        let sort = values.get("sort")?;
        sort.only(&["enable", "location", "column", "direction"])?;
        let scopes = [("pane", InputScope::Pane), ("screen", InputScope::Screen)];
        let result = Self {
            filter_enabled: filter.get("enable")?.boolean()?,
            filter_location: filter.get("location")?.choice(&scopes)?,
            input: values.get("input")?.choice(&[
                ("reserved", InputPresentation::Reserved),
                ("bottomBorder", InputPresentation::BottomBorder),
                (
                    "bottomOverlay",
                    InputPresentation::Overlay(OverlayStyle::Bottom),
                ),
                (
                    "floating",
                    InputPresentation::Overlay(OverlayStyle::Floating),
                ),
            ])?,
            columns: values.get("columns")?.strings()?,
            sort_location: sort.get("location")?.choice(&scopes)?,
            sort_enabled: sort.get("enable")?.boolean()?,
            sort_column: sort.get("column")?.string()?,
            sort_direction: sort.get("direction")?.choice(&[
                ("ascending", Direction::Ascending),
                ("descending", Direction::Descending),
            ])?,
        };
        if result.filter_enabled.value && !filtering {
            return Err(filter
                .get("enable")?
                .error("Filtering is unsupported by this widget"));
        }
        let columns = &result.columns.value;
        if !available.is_empty() && columns.is_empty() {
            return Err(values
                .get("columns")?
                .error("A table needs at least one displayed column"));
        }
        for (index, column) in columns.iter().enumerate() {
            if !available.iter().any(|c| &c.name == column) || columns[..index].contains(column) {
                return Err(values
                    .get("columns")?
                    .error(format!("Unknown or repeated column {column:?}")));
            }
        }
        if result.sort_enabled.value
            && (!columns.contains(&result.sort_column.value)
                || !available
                    .iter()
                    .any(|c| c.name == result.sort_column.value && c.sortable))
        {
            return Err(sort.get("column")?.error(format!("Sort column {:?} must be displayed and sortable (sort from {:?}; columns from {:?})",result.sort_column.value,result.sort_column.layer,result.columns.layer)).related(&result.columns.source).related(&result.sort_enabled.source));
        }
        Ok(result)
    }
}
impl<Id: Ord + Clone> Table<Id> {
    pub fn layout_columns(&self) -> Vec<ColumnInfo> {
        self.columns
            .iter()
            .enumerate()
            .map(|(index, c)| ColumnInfo {
                name: c.title.clone(),
                sortable: self.sort_ranks[index].is_some(),
            })
            .collect()
    }
    pub fn layout_defaults(&self) -> Options {
        let sort = self.default_sort;
        Options::object([
            (
                "filter",
                Options::object([("enable", false.into()), ("location", "pane".into())]),
            ),
            ("input", "bottomBorder".into()),
            (
                "columns",
                self.columns
                    .iter()
                    .map(|c| c.title.clone())
                    .collect::<Vec<_>>()
                    .into(),
            ),
            (
                "sort",
                Options::object([
                    ("enable", sort.is_some().into()),
                    ("location", "pane".into()),
                    (
                        "column",
                        sort.map(|s| self.columns[s.column].title.clone())
                            .unwrap_or_default()
                            .into(),
                    ),
                    (
                        "direction",
                        if sort.is_some_and(|s| s.direction == Direction::Descending) {
                            "descending"
                        } else {
                            "ascending"
                        }
                        .into(),
                    ),
                ]),
            ),
        ])
    }
    pub fn layout_settings(&self, filtering: bool) -> WidgetSettings {
        let columns = self.layout_columns();
        WidgetSettings::new(self.layout_defaults(), move |values| {
            TableSettings::decode(values, filtering, &columns)
        })
    }
}
