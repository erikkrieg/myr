use super::{Direction, Table};
use crate::{
    input_area::{InputPlacement, InputPresentation, InputScope, OverlayStyle},
    layout::{Error, Options, Setting, WidgetSettings},
};

/// Column metadata used to validate table layout settings.
#[derive(Clone, Debug)]
pub struct ColumnInfo {
    /// Title used in layout settings. Configurable tables require unique, nonempty titles.
    pub name: String,
    /// Whether the column defines a sort key, even if sorting is currently disabled.
    pub sortable: bool,
}

/// An opt-in settings contract for hosts that expose table projection and sorting.
#[derive(Clone, Debug)]
pub struct TableSettings {
    /// Whether the layout enables filtering. Defaults to `false`.
    pub filter_enabled: Setting<bool>,
    /// Bounds for the filter input, either the pane or the screen.
    pub filter_location: Setting<InputScope>,
    /// Presentation shared by the filter and sort inputs. Defaults to `BottomBorder`.
    pub input: Setting<InputPresentation>,
    /// Column titles to display, in order. Each title must occur at most once.
    pub columns: Setting<Vec<String>>,
    /// Bounds for the sort picker, either the pane or the screen.
    pub sort_location: Setting<InputScope>,
    /// Whether the layout enables sorting. Defaults to `true` when a default sort is declared.
    pub sort_enabled: Setting<bool>,
    /// Title of the default sort column. When sorting is enabled it must be shown and sortable.
    pub sort_column: Setting<String>,
    /// Initial ordering of the configured sort column.
    pub sort_direction: Setting<Direction>,
}
impl TableSettings {
    /// Combines the filter scope and shared input presentation, even if filtering is disabled.
    pub fn filter_placement(&self) -> InputPlacement {
        InputPlacement {
            scope: self.filter_location.value,
            presentation: self.input.value,
        }
    }
    /// Combines the sort scope and shared input presentation, even if sorting is disabled.
    pub fn sort_placement(&self) -> InputPlacement {
        InputPlacement {
            scope: self.sort_location.value,
            presentation: self.input.value,
        }
    }
    /// Resolves the sort title to its zero-based index in `columns`. Returns `None`
    /// when sorting is disabled or the title is absent.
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
    /// Returns titles and sort capabilities in layout order, including optional columns.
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
    /// Returns defaults for all current columns in order, with filtering off and both
    /// inputs on the pane's bottom border. A declared default sort enables sorting.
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
    /// Builds a schema that resolves layout options into `TableSettings` for these columns.
    /// Pass `true` to allow layouts to enable filtering. Filtering stays off by default.
    pub fn layout_settings(&self, filtering: bool) -> WidgetSettings {
        let columns = self.layout_columns();
        WidgetSettings::new(self.layout_defaults(), move |values| {
            TableSettings::decode(values, filtering, &columns)
        })
    }
}
