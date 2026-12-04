//! File processing without any UI types, so it is tested without a window: text decoding (UTF-8
//! with a byte order mark, invalid bytes), CSV chunking on the `csv` crate (RFC 4180: quoted fields
//! with commas, doubled quotes and newlines), and the sort of a column.
//!
//! A CSV table is stored compactly: rows come in chunks of `CHUNK_ROWS`, each chunk is one
//! `String` that holds every field back to back plus one end offset per field. 100,000 rows of
//! 12 columns are 1.2 million fields, which would be 1.2 million allocations as `Vec<String>`.

use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// Rows per chunk (the unit the parser hands to the UI while the file is still being read).
pub const CHUNK_ROWS: usize = 4096;

/// Text of a file after decoding.
pub struct Decoded {
    pub text: String,
    /// The file started with a UTF-8 byte order mark (removed).
    pub bom: bool,
    /// Invalid byte sequences, each replaced by U+FFFD.
    pub invalid: usize,
}

/// UTF-8 text from `bytes`: a leading byte order mark is dropped and every invalid sequence
/// becomes U+FFFD (counted), so a file with bad bytes still opens.
pub fn decode_text(bytes: &[u8]) -> Decoded {
    let (bytes, bom) = match bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        Some(rest) => (rest, true),
        None => (bytes, false),
    };
    let mut text = String::with_capacity(bytes.len());
    let mut invalid = 0;
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        if !chunk.invalid().is_empty() {
            text.push('\u{FFFD}');
            invalid += 1;
        }
    }
    Decoded { text, bom, invalid }
}

/// Up to `CHUNK_ROWS` rows: all fields in `data`, `ends[i]` is the end offset of field `i`.
#[derive(Default)]
pub struct Chunk {
    data: String,
    ends: Vec<u32>,
}

impl Chunk {
    pub fn rows(&self, columns: usize) -> usize {
        self.ends.len().checked_div(columns).unwrap_or(0)
    }

    fn field(&self, index: usize) -> &str {
        let start = if index == 0 {
            0
        } else {
            self.ends[index - 1] as usize
        };
        &self.data[start..self.ends[index] as usize]
    }
}

/// A CSV file: the header record and the rows, in chunks.
#[derive(Default)]
pub struct CsvTable {
    pub headers: Vec<String>,
    chunks: Vec<Chunk>,
    rows: usize,
}

impl CsvTable {
    pub fn new(headers: Vec<String>) -> Self {
        Self {
            headers,
            ..Default::default()
        }
    }

    pub fn columns(&self) -> usize {
        self.headers.len()
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Appends a chunk produced by `CsvParser::next_chunk`.
    pub fn push(&mut self, chunk: Chunk) {
        self.rows += chunk.rows(self.columns());
        self.chunks.push(chunk);
    }

    /// The text of one cell (empty when out of range).
    pub fn cell(&self, row: usize, column: usize) -> &str {
        let columns = self.columns();
        if row >= self.rows || column >= columns {
            return "";
        }
        self.chunks[row / CHUNK_ROWS].field(row % CHUNK_ROWS * columns + column)
    }

    /// True when every non-empty cell among the first `sample` rows of `column` is a number
    /// (the column is right-aligned and sorts numerically).
    pub fn looks_numeric(&self, column: usize, sample: usize) -> bool {
        let mut seen = false;
        for row in 0..self.rows.min(sample) {
            let cell = self.cell(row, column).trim();
            if cell.is_empty() {
                continue;
            }
            if cell.parse::<f64>().is_err() {
                return false;
            }
            seen = true;
        }
        seen
    }
}

/// Streaming CSV reader over decoded text, on the `csv` crate (RFC 4180: quoted commas, doubled
/// quotes, newlines inside fields, CRLF; blank lines are skipped). Rows of any length are read
/// (`flexible`), and `next_chunk` pads or cuts them to the header's width.
pub struct CsvParser<'a> {
    reader: csv::Reader<&'a [u8]>,
    length: usize,
    record: csv::StringRecord,
}

impl<'a> CsvParser<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            reader: csv::ReaderBuilder::new()
                .has_headers(false)
                .flexible(true)
                .from_reader(text.as_bytes()),
            length: text.len(),
            record: csv::StringRecord::new(),
        }
    }

    /// Fraction of the text consumed.
    pub fn progress(&self) -> f32 {
        if self.length == 0 {
            1.0
        } else {
            (self.reader.position().byte() as f32 / self.length as f32).min(1.0)
        }
    }

    /// The header record (empty at the end of the text or on a read error).
    pub fn headers(&mut self) -> Vec<String> {
        match self.reader.read_record(&mut self.record) {
            Ok(true) => self.record.iter().map(str::to_string).collect(),
            _ => Vec::new(),
        }
    }

    /// The next chunk of up to `CHUNK_ROWS` rows of `columns` fields (short records are padded
    /// with empty fields, long ones cut). `None` at the end of the text. A record the reader
    /// cannot parse ends the file.
    pub fn next_chunk(&mut self, columns: usize) -> Option<Chunk> {
        let mut chunk = Chunk::default();
        let mut rows = 0;
        while rows < CHUNK_ROWS {
            if !matches!(self.reader.read_record(&mut self.record), Ok(true)) {
                break;
            }
            for index in 0..columns {
                chunk.data.push_str(self.record.get(index).unwrap_or(""));
                chunk.ends.push(chunk.data.len() as u32);
            }
            rows += 1;
        }
        (rows > 0).then_some(chunk)
    }
}

/// Parses all of `text` (tests); the app streams chunks instead.
#[cfg(test)]
pub fn parse_csv(text: &str, cancel: &AtomicBool) -> Option<CsvTable> {
    let mut parser = CsvParser::new(text);
    let mut table = CsvTable::new(parser.headers());
    if table.columns() == 0 {
        return Some(table);
    }
    while let Some(chunk) = parser.next_chunk(table.columns()) {
        if cancel.load(AtomicOrdering::Relaxed) {
            return None;
        }
        table.push(chunk);
    }
    Some(table)
}

/// Row indices of `table` ordered by `column`: numbers compare as numbers when every cell is
/// one (an empty cell counts as the smallest), anything else compares as text. Equal keys keep
/// their file order, also when descending. `None` when `cancel` is set.
pub fn sort_rows(
    table: &CsvTable,
    column: usize,
    ascending: bool,
    cancel: &AtomicBool,
) -> Option<Vec<u32>> {
    let rows = table.rows();
    let mut order: Vec<u32> = (0..rows as u32).collect();
    let numbers: Option<Vec<f64>> = (0..rows)
        .map(|row| {
            let cell = table.cell(row, column).trim();
            if cell.is_empty() {
                Some(f64::NEG_INFINITY)
            } else {
                cell.parse::<f64>().ok()
            }
        })
        .collect();
    if cancel.load(AtomicOrdering::Relaxed) {
        return None;
    }
    let direction = |ordering: Ordering| {
        if ascending {
            ordering
        } else {
            ordering.reverse()
        }
    };
    match numbers {
        Some(numbers) => {
            order.sort_by(|a, b| direction(numbers[*a as usize].total_cmp(&numbers[*b as usize])))
        }
        None => order.sort_by(|a, b| {
            direction(
                table
                    .cell(*a as usize, column)
                    .cmp(table.cell(*b as usize, column)),
            )
        }),
    }
    (!cancel.load(AtomicOrdering::Relaxed)).then_some(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    static NEVER: AtomicBool = AtomicBool::new(false);

    #[test]
    fn a_byte_order_mark_is_dropped_and_invalid_bytes_are_replaced() {
        let decoded = decode_text(b"\xEF\xBB\xBFid,name\n1,Zo\xC3\xAB\n");
        assert!(decoded.bom);
        assert_eq!(decoded.invalid, 0);
        assert_eq!(decoded.text, "id,name\n1,Zo\u{eb}\n");

        let decoded = decode_text(b"a,\xFF\xFE,b\n");
        assert!(!decoded.bom);
        assert_eq!(decoded.invalid, 2);
        assert_eq!(decoded.text, "a,\u{fffd}\u{fffd},b\n");
    }

    #[test]
    fn quoted_fields_keep_commas_quotes_and_newlines() {
        let text = "id,note\r\n1,\"a, b\"\r\n2,\"say \"\"hi\"\"\nsecond line\"\n\n3,plain";
        let table = parse_csv(text, &NEVER).expect("parsed");
        assert_eq!(table.headers, ["id", "note"]);
        assert_eq!(table.rows(), 3);
        assert_eq!(table.cell(0, 1), "a, b");
        assert_eq!(table.cell(1, 1), "say \"hi\"\nsecond line");
        assert_eq!((table.cell(2, 0), table.cell(2, 1)), ("3", "plain"));
    }

    #[test]
    fn short_rows_are_padded_and_long_rows_cut() {
        let table = parse_csv("a,b,c\n1\n1,2,3,4,5\n", &NEVER).expect("parsed");
        assert_eq!(table.rows(), 2);
        assert_eq!(
            (table.cell(0, 0), table.cell(0, 1), table.cell(0, 2)),
            ("1", "", "")
        );
        assert_eq!((table.cell(1, 2), table.cell(2, 0)), ("3", ""));
    }

    #[test]
    fn rows_beyond_one_chunk_are_found() {
        let mut text = String::from("n,sq\n");
        for n in 0..CHUNK_ROWS * 2 + 7 {
            text.push_str(&format!("{n},{}\n", n * n));
        }
        let table = parse_csv(&text, &NEVER).expect("parsed");
        assert_eq!(table.rows(), CHUNK_ROWS * 2 + 7);
        assert_eq!(table.cell(CHUNK_ROWS + 3, 0), (CHUNK_ROWS + 3).to_string());
        let last = CHUNK_ROWS * 2 + 6;
        assert_eq!(table.cell(last, 1), (last * last).to_string());
    }

    #[test]
    fn a_cancelled_parse_returns_nothing() {
        let cancel = AtomicBool::new(true);
        assert!(parse_csv("a\n1\n", &cancel).is_none());
    }

    #[test]
    fn sorting_is_numeric_for_numbers_text_otherwise_and_stable() {
        let table = parse_csv("n,t\n10,b\n9,a\n9,c\n,b\n", &NEVER).expect("parsed");
        assert!(table.looks_numeric(0, 10));
        assert!(!table.looks_numeric(1, 10));
        // 9 < 10 as numbers (as text "10" < "9"); the empty cell is the smallest; ties keep
        // their order.
        assert_eq!(sort_rows(&table, 0, true, &NEVER), Some(vec![3, 1, 2, 0]));
        assert_eq!(sort_rows(&table, 0, false, &NEVER), Some(vec![0, 1, 2, 3]));
        assert_eq!(sort_rows(&table, 1, true, &NEVER), Some(vec![1, 0, 3, 2]));
    }
}
