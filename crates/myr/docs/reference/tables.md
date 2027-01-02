# Tables and selection

[Documentation](../guide.md) / Reference / Tables

<details>
<summary>Table of contents</summary>

- [Declare the columns](#declare-the-columns)
- [Apply and display the same sort](#apply-and-display-the-same-sort)
- [Share a model between views](#share-a-model-between-views)
- [Retain table interaction](#retain-table-interaction)
- [Use stable row identities](#use-stable-row-identities)
- [Refresh cached cells](#refresh-cached-cells)
- [Lists can share table spacing](#lists-can-share-table-spacing)
- [Fit columns to the viewport](#fit-columns-to-the-viewport)
- [Keep column widths stable across filters](#keep-column-widths-stable-across-filters)
- [Keep totals aligned](#keep-totals-aligned)

</details>

**Format a cell for the reader; sort it by the underlying value.** Myr keeps those
two declarations together so a currency string or chart bar never becomes an accidental sort key.

## Declare the columns

```rust
use myr::table::{Column, Direction, Table};

struct Record {
    name: String,
    amount_in_cents: i128,
}

let records = vec![(42, Record {
    name: "Example".into(),
    amount_in_cents: 125,
})];

let table = Table::new(vec![
    Column::text("Name", |r: &Record| r.name.clone().into())
        .sort_by(|r| r.name.to_lowercase())
        .default_sort(Direction::Ascending),
    Column::value("Amount", |r: &Record| format!("{} cents", r.amount_in_cents).into())
        .sort_by(|r| r.amount_in_cents),
    Column::content("Action", |_: &Record| "Open".into())
        .unsortable(),
], records, None).unwrap();

assert_eq!(table.sort_choices().len(), 4);
```

| Column | Reader sees | Sorting compares |
| --- | --- | --- |
| Name | `Example` | Lowercase name |
| Amount | `125 cents` | Integer `125` |
| Action | `Open` | Nothing: sorting is disabled |

> [!IMPORTANT]
> Every column builder must end in `sort_by` or `unsortable`. If any columns are
> sortable, **exactly one** must declare the default direction. These checks also
> apply to empty tables.

For dates use a date type or normalized ISO date; for money use exact decimals
or integer units; for a share bar use the underlying number. The host chooses
text collation and where missing values belong.

## Apply and display the same sort

```text
construct / rebuild table
          ↓
apply retained Sort, or declared default
          ↓
render cached rows + matching sort label
```

| API | Use |
| --- | --- |
| `table.default_sort()` | Initialize retained view state |
| `table.sort(&mut rows, None)` | Apply the declared default |
| `table.sort_label(None)` | Display that default's column and direction |
| `table.sort(&mut rows, choice.sort)` | Apply an explicit choice |
| `table.sort_choices()` | Populate the sort picker |

Register `table::sort_binding(pane_id)` and handle `Action::Sort` in the host.
Fully unsortable tables keep supplied order and expose no sort control. Disabled
columns cannot be sorted even by a direct API call.

A new table or grouping should start at its first sorted row. Filtering and refresh
should preserve the current record and chosen sort. Equal keys retain their previous
relative order. `TableSession::replace` and `replace_items` select the first sorted
row when an empty view receives data; hosts do not need to reset the cursor.

## Share a model between views

Keep the domain records in the application. Build a `TableModel` when those
records change. Pair each record with one `Item` to supply both its ID and
search text. Columns can borrow records during formatting. Myr keeps the
display cells, sort ranks and search index after those borrows end.

```rust
use myr::{picker::Item, table::{Column, Direction, TableModel}};

let records = [(7, "Orchard"), (9, "Meadow")];
let model = TableModel::new(
    vec![Column::text("Place", |name: &&str| (*name).into())
        .sort_by(|name| name.to_lowercase())
        .default_sort(Direction::Ascending)],
    records.iter().map(|&(id, name)| (Item::new(id, name, ""), name)),
).unwrap();

let mut browse = model.widget();
let mut compare = model.widget();
browse.rows_mut().select(&7);
assert_eq!(compare.rows().current(), Some(&9));

let selected = *browse.rows().current().unwrap();
assert!(compare.rows_mut().select(&selected));
```

Each call to `widget()` starts an independent query, sort, cursor, set of
marks and viewport. A host can keep `selected` above the screens and apply it
only in panes that should follow the selection. If the ID is filtered out,
`select` returns `false` and leaves that pane's cursor alone. Use
[`with_selection_events`](../recipes/pointer-tables.md) to receive changes as
the user moves. For a dialog, use `ChoiceDialog::from_model(pane, title, &model)`.

| Task | Operation |
| --- | --- |
| Publish new data to one or more views | Call `widget.replace_model(&next)?` on each. Surviving IDs keep their local selection. |
| Share cells with a smaller set of searchable items | Use `TableModel::from_items(model.table().clone(), items)?`. |
| Copy interaction state into another compatible view | Pass `widget.save_state()`'s snapshot to `other.restore_state(&snapshot)?`. |
| Leave a visit inactive | Keep the snapshot from `widget.take_state()`. This also releases the visible order, its lookup index and hit areas. |
| Reactivate a visit | Call `widget.restore_state(&snapshot)?` before using it. Rebuild both the draft filter and the state Esc will restore. |

Snapshots include stable IDs and a scroll offset. They exclude temporary
menus and prefix keys. Apply a snapshot to a model with the same column
meanings. Missing IDs lose their marks, and a missing cursor falls back
to the first match. Application-managed projections return `None` from both
snapshot methods since the host owns their order and matching rules.

## Retain table interaction

Use `TableWidget::from_items(table, items)?` if you already have a table and items.
The items supply stable IDs and search text. Each ID needs a formatted row.
Myr applies the initial sort and focuses the first visible row. Read the
selection with `widget.rows().current()` or move it with
`widget.rows_mut().select(&id)`.

If you already have a picker or use application filtering, pass your prepared
session to `TableWidget::new(session)`. In Classic, both constructors place
clickable filter and sort controls above the columns. Use
`.with_controls_on_bottom_border()` to move them to the bottom border.
Other [interface styles](../ui-styling.md#interface-styles) use the bottom
edge automatically. A borderless pane uses the last content row.
While you edit a filter, the query editor replaces the controls.
Disabling filtering cancels any draft and clears the query. With local filtering,
the cursor stays on the selected row when the full list returns.

| When the data changes | Widget method |
| --- | --- |
| A shared model changes | `replace_model(&model)` reuses its search index and retains surviving visual endpoints |
| A setting hides some records or changes search terms | `replace_search_items(items)` keeps the formatted cells and sort ranks |
| Both records and search terms change | `replace_items(table, items)` rebuilds the index and ends any visual range |
| Readings change but searchable IDs and terms stay the same | `refresh(table, None)` reuses the index and updates the sort order |
| A live feed gains or loses records | `refresh(table, Some(items))` rebuilds the index and follows a visual range by ID |

Both forms of `refresh` keep a visual range while both endpoints remain visible.
If an endpoint disappears, surviving explicit marks remain. Choosing a sort
manually ends the range. All four methods keep the active query and update
the results Escape restores. If validation fails, the old data stays in place.
These methods require local filtering. Use `TableSession::replace` for a host projection.

Use `TableSession::new(table, picker)` for filtering, selection and sorting together.
It implements `Widget`; forward dispatched actions, text keys and paste events, then
use `session.mode()` for the focused pane's input context. The host draws the filter
input and opens its preferred sort picker.

- `event(Event::Action(Action::Filter, 1), now)` starts a filter draft.
  Escape restores the saved query, marks and viewport. It also restores
  the cursor if its row still exists.
- `replace_items(table, items)` builds one new search index and uses it to
  refresh both the current query and the query saved when filtering began.
- `set_sort(choice.sort)` sorts visible rows and preserves the current ID
  and marks. If the host changes the order while editing a local filter,
  Escape restores the previous query with that new order.
- `set_sorting_enabled(false)` hides sorting controls and keeps the sort
  choice and typed values for when you re-enable sorting.
- `replace(table, picker, visible_ids)` applies fresh data or a
  host-specific filter projection while retaining interaction state.

The default matcher uses the picker's search text. Set
`session.filtering = Filtering::Application` to update the query without local
matching, then supply visible IDs and totals through `replace` after input events.
Keep all surviving IDs in the picker. A filter draft also remembers the rows
that Escape can restore. For those rows and marked rows, Myr can reuse cached
cells if their picker items and ordered column titles still match. Supply
fresh cells for every changed value, including changes outside the search
index. If required cells are missing or incompatible, `replace` returns an
error and leaves the session intact.

For example, suppose the table shows rows 1 and 2. A draft filter leaves
only row 2 visible while row 1 gets a new price. Build the table with both
rows and pass `vec![2]` as the visible IDs. On Escape, reproject the
restored query through `replace` before rendering or sorting. Cached cells
can show a row again, but only the host can restore totals and typed sort
keys. Sorting stays unavailable until those keys are supplied.
Removing an ID from the picker drops its mark from both views.

Clear `session.sort` before replacing a schema whose sortable columns differ.
For simpler views, `Table::view(&mut rows)` remains available without a session.

`Table::set_sorting_enabled` also works directly. Disabling preserves ranks and the
declared default, hides sort choices/labels, and rejects explicit sort requests.
Enabling returns an error if a column projection removed the declared default but
left other sortable columns; provide a displayed default in that projection first.

## Use stable row identities

`Rows` owns the visible ID order, current row, marks, visual range, and viewport.
The table caches formatted cells and sort ranks; it retains neither host records
nor formatting closures after construction.

| Change | Preserve / update |
| --- | --- |
| Sort or filter | Keep the current ID and marks, including hidden marks |
| Visibility/order changes | Cancel an uncommitted visual range |
| Records are deleted | Use `retain_marks` to remove obsolete marks |
| Row action | `action_targets` resolves marks/range before the cursor |
| Cursor moves | Redraw cached cells without re-querying or re-sorting |
| Palette changes | [Redraw cached semantic cells](#refresh-cached-cells) |

The host decides whether a particular action supports multiple targets.
Disabling `TableOptions::multi_select` on a `TableWidget` clears marks and visual
selection, including the state Escape can restore.

Copy uses the visible selection in display order, then hidden marks in ID order.
Each ID appears once. Only rendered cells receive the highlight. Without a
selection, copy uses the focused row. `Table::try_copy_text` returns an error if
any target lacks formatted cells. In that case `Table::copy_text` returns empty
text and the widget leaves the clipboard unchanged.

## Refresh cached cells

`Table::new` runs the formatters and computes sort ranks. A theme preview,
acceptance or cancellation only needs another draw with the active theme.
The table resolves semantic roles on that draw without formatting or sorting again.

| What changed | What to update |
| --- | --- |
| Palette for `.role(...)`, `.role_by(...)` or `Cell::spans` | Redraw the retained table. The cached role uses the new palette. |
| Explicit Ratatui style, including a color captured with `theme.line(...)` | Keep it if the color is intentionally fixed. To change it, rebuild the affected content or switch to a semantic role. |
| Record values, formatting rules, role assignments or sort keys | Build a fresh table and update the retained session with `replace_items` or `replace`. Keep stable IDs. |
| Totals alone | Replace the footer with `with_footer_cells` or `with_footer_rows`. Refit dataset widths if needed. |

A `.role_by(...)` closure chooses a role when the table is built. Only the
role's style changes at draw time. See [live theme edits](../recipes/themes.md#apply-edits-live)
and [compare a preview with a data refresh](../recipes/pointer-tables.md#preview-a-theme-and-refresh-the-data).

## Lists can share table spacing

Use `Table::without_header()` and omit footers for commands, sort choices, and
other column-aligned lists. `Column::content` measures visible cell content; hidden
headers do not expand the column.

```text
Name    ↑  ascending
Name    ↓  descending
Amount  ↑  ascending
Amount  ↓  descending
```

`ChoiceListView` combines a host table with picker state, pane styling, and input
placement. Search and command lists retain relevance order rather than exposing
a nested sort picker.

## Fit columns to the viewport

`Table::fit_viewport_columns()` opts into widths measured from the current scrolled
viewport, column headers and all footer rows. Content columns retain their full
measured width. Flexible columns first share available space toward their measured
content widths, then share any remaining space. Optional columns are dropped only
when the columns cannot fit with flexible columns at their minimum widths. Without this option,
content widths cover all cached rows and flexible columns share spare space equally.

Viewport sizing can move column boundaries when scrolling, filtering or resizing.
It uses cached cells; it does not reformat data, sort rows or change selection.

## Keep column widths stable across filters

Use `Table::fit_dataset_columns()` when rows of different lengths should stay
aligned as you scroll or filter. It measures all cached rows and the current
footers once and reserves two columns for the scrollbar. Resizing the pane
can still change the layout.

Set a representative widest footer before fitting. Later footer updates use
the same widths and may clip longer values. Call `fit_dataset_columns()` again
to measure a new dataset or a wider footer. If you project a subset of the
columns, their measurements follow them.

## Keep totals aligned

`Table::with_footer_rows` accepts one styled cell per column, per total row.
It uses the body's widths and alignment below one rule, outside scrolling and selection.
Use separate rows for values that cannot be combined, such as different currencies.

`chart::fraction_bar` renders a normalized fraction. The host computes the ratio
and missing-value policy; choose a theme accent such as `Role::Accent2` for its style.

**Related:** [Mouse and scrolling](interaction.md#mouse-and-scrolling) ·
[Focus styling](../ui-styling.md#focus-and-selection) · [Column source](../../src/table.rs)
