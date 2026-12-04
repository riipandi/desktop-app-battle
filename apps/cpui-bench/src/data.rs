//! Rows shown in the data grid.

use std::sync::Arc;

/// One grid row. The three text columns share one allocation (`name`, `category` and
/// `created_at` joined, with the end offsets of the first two), so loading 100,000 rows costs one
/// allocation per row, as the single-string list did.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub price: f64,
    text: String,
    name_end: u16,
    category_end: u16,
}

impl Row {
    pub fn new(id: i64, name: &str, category: &str, price: f64, created_at: &str) -> Row {
        let mut text = String::with_capacity(name.len() + category.len() + created_at.len());
        text.push_str(name);
        text.push_str(category);
        text.push_str(created_at);
        Row {
            id,
            price,
            name_end: name.len() as u16,
            category_end: (name.len() + category.len()) as u16,
            text,
        }
    }

    pub fn name(&self) -> &str {
        &self.text[..self.name_end as usize]
    }

    pub fn category(&self) -> &str {
        &self.text[self.name_end as usize..self.category_end as usize]
    }

    pub fn created_at(&self) -> &str {
        &self.text[self.category_end as usize..]
    }

    /// The row as one line, for "Copy row".
    pub fn line(&self) -> String {
        format!(
            "{}  {}  {}  {:.2}  {}",
            self.id,
            self.name(),
            self.category(),
            self.price,
            self.created_at()
        )
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "name": self.name(),
            "category": self.category(),
            "price": self.price,
            "created_at": self.created_at(),
        })
    }
}

/// Rows in the placeholder grid shown when the app runs without a database.
pub const PLACEHOLDER_ROWS: usize = 10_000;

/// The placeholder row `index`: only used without `--db` (unit tests, startup and idle runs),
/// because with a database every row comes from the `items` table.
pub fn placeholder_row(index: usize) -> Row {
    let id = index as i64 + 1;
    Row::new(
        id,
        &format!("placeholder item {id}"),
        "none",
        (id % 1000) as f64 / 10.0,
        "2024-01-01 00:00:00",
    )
}

/// Where the grid reads its rows from.
#[derive(Debug)]
pub enum Source {
    /// 10,000 generated rows, built while drawing (no memory held).
    Placeholder,
    /// Rows from SQLite or HTTP. Shared with the sort thread, so a sort copies nothing.
    Rows(Arc<Vec<Row>>),
}

impl Source {
    pub fn len(&self) -> usize {
        match self {
            Source::Placeholder => PLACEHOLDER_ROWS,
            Source::Rows(rows) => rows.len(),
        }
    }

    pub fn rows(rows: Vec<Row>) -> Source {
        Source::Rows(Arc::new(rows))
    }

    /// Row `index` of the data (not of the sorted view).
    pub fn row(&self, index: usize) -> Option<std::borrow::Cow<'_, Row>> {
        match self {
            Source::Placeholder => {
                (index < PLACEHOLDER_ROWS).then(|| std::borrow::Cow::Owned(placeholder_row(index)))
            }
            Source::Rows(rows) => rows.get(index).map(std::borrow::Cow::Borrowed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_keeps_its_columns_apart() {
        let row = Row::new(7, "alpha-000007", "books", 12.5, "2024-01-01 00:00:00");
        assert_eq!(row.name(), "alpha-000007");
        assert_eq!(row.category(), "books");
        assert_eq!(row.created_at(), "2024-01-01 00:00:00");
        assert_eq!(row.json()["price"], 12.5);
        assert!(row.line().contains("books"));
    }
}
