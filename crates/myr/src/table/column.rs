use super::{Cell, Width, sort};
use crate::theme::Role;
use ratatui::{layout::Alignment, text::Line};

#[derive(Clone, Debug)]
pub(super) struct Layout {
    pub title: String,
    pub width: Width,
    pub alignment: Option<Alignment>,
    pub optional: bool,
}

type Format<'a, R> = Box<dyn Fn(&R) -> Cell + 'a>;
type Rank<'a, R> = Box<dyn Fn(&[&R]) -> Vec<usize> + 'a>;

/// A column with an explicit sorting policy. Closures run when the table is built.
pub struct Column<'a, R> {
    pub(super) layout: Layout,
    pub(super) display: Format<'a, R>,
    pub(super) rank: Option<Rank<'a, R>>,
    pub(super) default_sort: Option<super::Direction>,
}

/// Choose `sort_by` or `unsortable` before passing a column to a table.
///
/// ```compile_fail
/// use myr::table::{Column, Table};
/// let _ = Table::new(vec![Column::text("Name", |s: &String| s.clone().into())],
///     vec![(1, "Example".to_owned())], None);
/// ```
pub struct ColumnBuilder<'a, R> {
    layout: Layout,
    display: Format<'a, R>,
}
impl<'a, R> Column<'a, R> {
    /// Builds a flexible column from a line per record, with a minimum width of eight cells.
    pub fn text(
        title: impl Into<String>,
        display: impl Fn(&R) -> Line<'static> + 'a,
    ) -> ColumnBuilder<'a, R> {
        Self::cell(title, move |row| Cell::from(display(row)))
    }
    /// Builds a flexible column with an eight-cell minimum. Return a `Cell` to give
    /// individual spans theme roles that resolve at draw time.
    pub fn cell(
        title: impl Into<String>,
        display: impl Fn(&R) -> Cell + 'a,
    ) -> ColumnBuilder<'a, R> {
        ColumnBuilder {
            layout: Layout {
                title: title.into(),
                width: Width::Flexible { min: 8 },
                alignment: None,
                optional: false,
            },
            display: Box::new(display),
        }
    }
    /// Fits the column to the formatted lines, footer cells and visible title.
    pub fn content(
        title: impl Into<String>,
        display: impl Fn(&R) -> Line<'static> + 'a,
    ) -> ColumnBuilder<'a, R> {
        let mut column = Self::text(title, display);
        column.layout.width = Width::Content;
        column
    }
    /// Fits the column to its content and right-aligns the title, values and footer.
    pub fn value(
        title: impl Into<String>,
        display: impl Fn(&R) -> Line<'static> + 'a,
    ) -> ColumnBuilder<'a, R> {
        let mut column = Self::content(title, display);
        column.layout.alignment = Some(Alignment::Right);
        column
    }
    /// Sets the initial direction for this column. A sortable table needs exactly one default.
    pub fn default_sort(mut self, direction: super::Direction) -> Self {
        self.default_sort = Some(direction);
        self
    }
    /// Lets a narrow pane hide this column. Optional columns disappear from right to left.
    pub fn optional(mut self) -> Self {
        self.layout.optional = true;
        self
    }
    /// Overrides the width policy while keeping the column's alignment.
    pub fn width(mut self, width: Width) -> Self {
        self.layout.width = width;
        self
    }
    /// Align the header, body and footer cells independently of their width or semantic roles.
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.layout.alignment = Some(alignment);
        self
    }
}
impl<'a, R: 'a> ColumnBuilder<'a, R> {
    /// Assigns one theme role to every span in the column's body cells.
    pub fn role(self, role: Role) -> Self {
        self.role_by(move |_| role)
    }

    /// Chooses one role per record at build time, replacing any roles on that cell's spans.
    pub fn role_by(mut self, role: impl Fn(&R) -> Role + 'a) -> Self {
        let display = self.display;
        self.display = Box::new(move |row| display(row).role(role(row)));
        self
    }

    /// Enables sorting by a key computed once per record when the table is built.
    /// Equal keys keep their current display order in either direction.
    pub fn sort_by<K: Ord>(self, key: impl Fn(&R) -> K + 'a) -> Column<'a, R> {
        Column {
            layout: self.layout,
            display: self.display,
            default_sort: None,
            rank: Some(Box::new(move |rows| {
                sort::ranks(
                    rows.iter()
                        .enumerate()
                        .map(|(i, row)| (i, key(row)))
                        .collect(),
                )
                .into_values()
                .collect()
            })),
        }
    }
    /// Finishes the column without a sort key, excluding it from the sort picker.
    pub fn unsortable(self) -> Column<'a, R> {
        Column {
            layout: self.layout,
            display: self.display,
            default_sort: None,
            rank: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{BuiltinTheme, Theme};

    #[test]
    fn row_roles_preserve_numeric_alignment_and_resolve_against_each_palette() {
        let column = Column::value("Amount", |value: &i32| value.to_string().into())
            .role_by(|value| {
                if *value < 0 {
                    Role::Negative
                } else {
                    Role::Positive
                }
            })
            .sort_by(|value| *value);
        assert_eq!(column.layout.alignment, Some(Alignment::Right));
        let negative = (column.display)(&-42);
        let positive = (column.display)(&7);
        for builtin in [BuiltinTheme::Paper, BuiltinTheme::Slate] {
            let theme = Theme::builtin(builtin, true);
            assert_eq!(
                negative.resolve(theme).spans[0].style.fg,
                theme.style(Role::Negative).fg
            );
            assert_eq!(
                positive.resolve(theme).spans[0].style.fg,
                theme.style(Role::Positive).fg
            );
        }
    }
}
