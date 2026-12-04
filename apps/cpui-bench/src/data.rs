//! Rows shown in the main list.

/// One list row. `text` is formatted on the thread that produced the row so the UI thread only
/// copies it into the frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub text: String,
}

impl Row {
    pub fn new(id: i64, name: &str, category: &str, price: f64, created_at: &str) -> Row {
        Row {
            id,
            text: format!("{name}  {category}  {price:>8.2}  {created_at}"),
        }
    }
}

/// Rows in the placeholder list shown before anything is loaded.
pub const PLACEHOLDER_ROWS: usize = 10_000;

/// Where the list reads its rows from.
#[derive(Debug)]
pub enum Source {
    /// 10,000 generated rows, formatted while drawing (no memory held).
    Placeholder,
    /// Rows from SQLite or HTTP.
    Rows(Vec<Row>),
}

impl Source {
    pub fn len(&self) -> usize {
        match self {
            Source::Placeholder => PLACEHOLDER_ROWS,
            Source::Rows(rows) => rows.len(),
        }
    }
}
