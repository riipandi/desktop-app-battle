//! The fixed work of the benchmark scenarios (docs/scenario-schema.md), so every app scrolls,
//! types, resizes and draws the same things.

/// Size the window gets once in `layout-stress`, in points.
pub const STRESS_RESIZE: (f32, f32) = (1200.0, 800.0);
/// Text of the first leaf in `layout-stress`: at the start, and after the change.
pub const STRESS_LEAF: [&str; 2] = ["0", "changed"];
/// Font size and line height of the leaves.
pub const STRESS_FONT: f32 = 12.0;
pub const STRESS_LINE: f32 = 16.0;
/// Width of the Name column in `table-resize`: before and after.
pub const NAME_WIDTHS: (f32, f32) = (240.0, 400.0);
/// Line (from 0) where `textarea-type` and `editor-type` type.
pub const TYPE_LINE: usize = 5_000;
/// Height of the plot in `chart-stream` and `chart-interact`.
pub const PLOT_HEIGHT: f32 = 300.0;
/// `term-resize` makes the window this much narrower.
pub const TERM_SHRINK: f32 = 224.0;

/// Where a scroll that has moved `travelled` is, in the same unit: down to `end`, back up to 0,
/// and down again.
pub fn sweep(travelled: f64, end: f64) -> f64 {
    let end = end.max(1.0);
    let at = travelled % (2.0 * end);
    if at <= end { at } else { 2.0 * end - at }
}

/// The CSV that `file-watch` rewrites: a header and `rows` data rows.
pub fn watch_csv(rows: usize) -> String {
    let mut text = String::from("id,name,value\n");
    for id in 1..=rows {
        text.push_str(&format!("{id},row-{id},{}\n", id * 7));
    }
    text
}

/// The `awk` program that fills the scrollback in `term-resize`: numbered lines of 156
/// characters, which wrap to 2 rows at the start and to 3 in the narrower window.
pub fn fill_program(lines: usize) -> String {
    let text = "abcdefghij".repeat(15);
    format!("BEGIN {{ for (i = 1; i <= {lines}; i++) printf \"%05d %s\\n\", i, \"{text}\" }}")
}

/// The `sh -c` script of `term-flood`: it waits for a newline, so the flood starts at the trigger
/// and the time to spawn the shell is not part of it.
pub fn flood_script(path: &str) -> String {
    format!("IFS= read -r _; exec /bin/cat '{path}'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sweep_turns_around_at_both_ends() {
        let at = [0.0, 4.0, 10.0, 13.0, 20.0, 24.0].map(|t| sweep(t, 10.0));
        assert_eq!(at, [0.0, 4.0, 10.0, 7.0, 0.0, 4.0]);
        assert_eq!(
            sweep(0.5, 0.0),
            0.5,
            "an empty list does not divide by zero"
        );
    }

    #[test]
    fn the_watched_csv_has_a_header_and_the_rows() {
        assert_eq!(watch_csv(2), "id,name,value\n1,row-1,7\n2,row-2,14\n");
    }

    #[test]
    fn the_fill_program_is_one_awk_block() {
        let program = fill_program(10_000);
        assert!(program.starts_with("BEGIN { for") && program.ends_with('}'));
        assert!(program.contains("i <= 10000;") && program.contains("\\n"));
    }
}
