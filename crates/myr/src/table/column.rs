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
    pub fn text(
        title: impl Into<String>,
        display: impl Fn(&R) -> Line<'static> + 'a,
    ) -> ColumnBuilder<'a, R> {
        Self::cell(title, move |row| Cell::from(display(row)))
    }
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
    pub fn content(
        title: impl Into<String>,
        display: impl Fn(&R) -> Line<'static> + 'a,
    ) -> ColumnBuilder<'a, R> {
        let mut column = Self::text(title, display);
        column.layout.width = Width::Content;
        column
    }
    pub fn value(
        title: impl Into<String>,
        display: impl Fn(&R) -> Line<'static> + 'a,
    ) -> ColumnBuilder<'a, R> {
        let mut column = Self::content(title, display);
        column.layout.alignment = Some(Alignment::Right);
        column
    }
    pub fn default_sort(mut self, direction: super::Direction) -> Self {
        self.default_sort = Some(direction);
        self
    }
    pub fn optional(mut self) -> Self {
        self.layout.optional = true;
        self
    }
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
    pub fn role(self, role: Role) -> Self {
        self.role_by(move |_| role)
    }

    pub fn role_by(mut self, role: impl Fn(&R) -> Role + 'a) -> Self {
        let display = self.display;
        self.display = Box::new(move |row| display(row).role(role(row)));
        self
    }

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
