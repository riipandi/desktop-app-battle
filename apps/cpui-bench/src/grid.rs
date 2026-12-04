//! The data grid: columns, row comparison and the sort job. cpui's `Table` widget draws the
//! header, resizes columns, selects rows and scrolls; it does not sort (the app sorts the rows),
//! so sorting 100,000 rows runs here, on a thread, and returns an order for the table to follow.

use std::cmp::Ordering;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Instant;

use cpui::{Sort, Waker};

use crate::data::Row;

/// Column titles in grid order (docs/design.md); the index is what `Sort::column` carries.
pub const TITLES: [&str; 5] = ["ID", "Name", "Category", "Price", "Created"];
/// The database column behind each grid column, as the scenarios report it.
pub const KEYS: [&str; 5] = ["id", "name", "category", "price", "created_at"];
/// Declared widths in logical pixels (docs/design.md); the last column takes the rest.
pub const WIDTHS: [f32; 4] = [80.0, 240.0, 140.0, 110.0];
/// The column the `table-resize` scenario drags, and its declared width.
pub const NAME_COLUMN: usize = 1;
pub const NAME_WIDTH: f32 = WIDTHS[NAME_COLUMN];
/// The column the `table-sort` scenario sorts.
pub const PRICE_COLUMN: usize = 3;

/// Position of the sparkline column between Price and Created. It has no data of its own and is
/// not sortable; the columns after it are one further right than in `TITLES`.
pub const TREND_COLUMN: usize = 4;

/// The index in `TITLES` and `KEYS` of the table column at position `column`.
pub fn data_column(column: usize) -> usize {
    if column >= TREND_COLUMN {
        column.saturating_sub(1)
    } else {
        column
    }
}

pub fn column_key(column: usize) -> &'static str {
    KEYS.get(data_column(column)).copied().unwrap_or("?")
}

/// `2024-01-01 02:11:59` as `Jan 1, 2024, 02:11` (en-US `MMM d, yyyy, HH:mm`). Text that does not
/// have the database's shape is shown as it is.
pub fn format_created(text: &str) -> std::borrow::Cow<'_, str> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parse = || -> Option<String> {
        let (date, time) = text.split_once(' ')?;
        let mut parts = date.split('-');
        let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
        let month: usize = month.parse().ok()?;
        let day: u32 = day.parse().ok()?;
        let time = time.get(..5)?;
        Some(format!(
            "{} {day}, {year}, {time}",
            MONTHS.get(month.checked_sub(1)?)?
        ))
    };
    parse().map_or(std::borrow::Cow::Borrowed(text), std::borrow::Cow::Owned)
}

/// Ascending order of two rows by `column`; ties keep their loaded order (the sort is stable).
pub fn compare(a: &Row, b: &Row, column: usize) -> Ordering {
    match column {
        0 => a.id.cmp(&b.id),
        1 => a.name().cmp(b.name()),
        2 => a.category().cmp(b.category()),
        3 => a.price.total_cmp(&b.price),
        _ => a.created_at().cmp(b.created_at()),
    }
}

/// The permutation that lists `rows` in `sort` order: `order[view_row]` is the data row.
pub fn sorted_order(rows: &[Row], sort: Sort) -> Vec<u32> {
    let mut order: Vec<u32> = (0..rows.len() as u32).collect();
    let column = data_column(sort.column);
    order.sort_by(|&a, &b| sort.order(compare(&rows[a as usize], &rows[b as usize], column)));
    order
}

/// A finished sort, sent back to the UI thread.
pub struct Sorted {
    pub seq: u64,
    pub order: Vec<u32>,
    /// When the worker finished (before the UI thread saw the message).
    pub at: Instant,
}

/// Sorts on a new thread and wakes the app with the result.
pub fn spawn_sort(
    rows: Arc<Vec<Row>>,
    sort: Sort,
    seq: u64,
    results: Sender<Sorted>,
    waker: Waker,
) {
    let spawned = std::thread::Builder::new()
        .name("grid-sort".into())
        .spawn(move || {
            let order = sorted_order(&rows, sort);
            let _ = results.send(Sorted {
                seq,
                order,
                at: Instant::now(),
            });
            waker.wake();
        });
    if let Err(error) = spawned {
        eprintln!("cpui-bench: cannot start the sort thread: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_the_design_format() {
        assert_eq!(format_created("2024-01-01 02:11:59"), "Jan 1, 2024, 02:11");
        assert_eq!(format_created("2024-12-31 23:05:00"), "Dec 31, 2024, 23:05");
        assert_eq!(format_created("not a date"), "not a date");
    }

    fn rows() -> Vec<Row> {
        vec![
            Row::new(1, "bravo", "tools", 9.5, "2024-01-03"),
            Row::new(2, "alpha", "books", 30.25, "2024-01-01"),
            Row::new(3, "alpha", "games", 2.0, "2024-01-02"),
        ]
    }

    #[test]
    fn sorts_every_column_both_ways_and_keeps_ties_in_load_order() {
        let rows = rows();
        assert_eq!(sorted_order(&rows, Sort::ascending(0)), [0, 1, 2]);
        assert_eq!(sorted_order(&rows, Sort::descending(0)), [2, 1, 0]);
        // Rows 1 and 2 share the name "alpha": the lower index stays first when ascending.
        assert_eq!(sorted_order(&rows, Sort::ascending(1)), [1, 2, 0]);
        assert_eq!(sorted_order(&rows, Sort::ascending(2)), [1, 2, 0]);
        assert_eq!(sorted_order(&rows, Sort::ascending(3)), [2, 0, 1]);
        assert_eq!(sorted_order(&rows, Sort::descending(3)), [1, 0, 2]);
        // Column 4 is the sparkline; Created is column 5 of the table.
        assert_eq!(sorted_order(&rows, Sort::ascending(5)), [1, 2, 0]);
    }
}
