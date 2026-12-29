//! The views of the Files window and route: the CSV table and the Markdown rows, with the header
//! (file name, Watch, Cancel, Open File…) and the status bar around them.

use std::time::Duration;

use cpui::{Align, Color, Font, IconName, RichTextUi, TableColumn, Theme, Ui};

use crate::cmd::Cmd;
use crate::files::{FilesState, Kind, Phase};
use crate::markdown::{BODY, CODE, Edge, PAD, ROW_H, Row, Seg};

/// Height of the header and of the status bar (docs/design.md).
const HEADER: f32 = 44.0;
const STATUS: f32 = 28.0;
/// Frame stamp of the last drop that was handled, so one drop opens once.
static LAST_DROP: std::sync::Mutex<Option<Duration>> = std::sync::Mutex::new(None);

/// The whole view. `left` is the width of whatever sits left of it in the window (the sidebar),
/// which the Markdown wrap needs.
pub fn show(ui: &mut Ui<'_>, files: &mut FilesState, left: f32, commands: &mut Vec<Cmd>) {
    files.set_waker(ui.waker());
    let stamp = ui.elapsed();
    if let Some(path) = ui.dropped_files().first().cloned()
        && LAST_DROP
            .lock()
            .is_ok_and(|mut last| last.replace(stamp) != Some(stamp))
    {
        files.open(path);
    }
    let theme = ui.theme();
    let hovering = ui.files_hovering();
    let name = files
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .map_or("Files".to_string(), |n| n.to_string_lossy().into_owned());
    let status = if hovering {
        "Release to open the file".to_string()
    } else {
        files.status()
    };
    let width = (ui.window_size().0 - left).max(200.0);
    ui.column().fill().children(|ui| {
        ui.row()
            .w_fill()
            .h(HEADER)
            .px(16)
            .gap(12)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                ui.text(name.as_str()).font_bold();
                if let Some(kind) = files.kind {
                    ui.text(match kind {
                        Kind::Csv => "CSV",
                        Kind::Markdown => "Markdown",
                    })
                    .muted()
                    .text_sm();
                }
                ui.spacer();
                let mut watch = files.watch;
                if ui.switch(&mut watch, "Watch").changed() {
                    files.set_watch(watch);
                }
                if files.loading() && ui.button("Cancel").small().clicked() {
                    files.cancel_load();
                }
                if ui.button("Open File\u{2026}").small().clicked() {
                    commands.push(Cmd::OpenFile);
                }
            });
        ui.separator();
        ui.column()
            .w_fill()
            .h_fill()
            .children(|ui| body(ui, files, left, width, &theme, commands));
        ui.separator();
        ui.row()
            .w_fill()
            .h(STATUS)
            .px(16)
            .gap(12)
            .items_center()
            .bg(theme.surface)
            .children(|ui| {
                ui.text(status.as_str()).muted().text_sm();
                if let Some(warning) = &files.warning {
                    ui.text(warning.as_str())
                        .text_sm()
                        .text_color(theme.warning);
                }
                ui.spacer();
                if files.loading() {
                    ui.progress(f64::from(files.progress)).w(120);
                }
            });
    });
}

fn body(
    ui: &mut Ui<'_>,
    files: &mut FilesState,
    left: f32,
    width: f32,
    theme: &Theme,
    commands: &mut Vec<Cmd>,
) {
    if files.has_content() {
        match files.kind {
            Some(Kind::Csv) => csv_view(ui, files, left),
            _ => markdown_view(ui, files, width, theme),
        }
        return;
    }
    match files.phase.clone() {
        Phase::Loading => {
            ui.column()
                .fill()
                .items_center()
                .justify_center()
                .gap(12)
                .children(|ui| {
                    ui.spinner();
                    ui.text("Opening the file\u{2026}").muted();
                });
        }
        Phase::Failed(message) => {
            ui.empty("Could not open the file")
                .icon(IconName::Alert)
                .description(message)
                .children(|ui| {
                    ui.row().gap(8).children(|ui| {
                        if files.path.is_some() && ui.button("Try Again").clicked() {
                            files.reload();
                        }
                        if ui.button("Open File\u{2026}").clicked() {
                            commands.push(Cmd::OpenFile);
                        }
                    });
                });
        }
        Phase::Cancelled => {
            ui.empty("Opening was cancelled")
                .icon(IconName::Folder)
                .description("Nothing was changed. Open the file again to load it.")
                .children(|ui| {
                    if ui.button("Open File\u{2026}").clicked() {
                        commands.push(Cmd::OpenFile);
                    }
                });
        }
        _ => {
            ui.empty("No file open")
                .icon(IconName::Folder)
                .description("Open a CSV or Markdown file, or drop one on this window.")
                .children(|ui| {
                    if ui.button("Open File\u{2026}").clicked() {
                        commands.push(Cmd::OpenFile);
                    }
                });
    let to_top = std::mem::take(&mut files.csv.to_top);
        }
    }
}

fn csv_view(ui: &mut Ui<'_>, files: &mut FilesState, left: f32) {
    let mut sort = files.csv.sort;
    let mut widths = std::mem::take(&mut files.csv.col_widths);
    let mut selected = files.csv.selected;
    let csv = &files.csv;
    let count = csv.headers.len();
    let columns: Vec<TableColumn> = csv
        .headers
        .iter()
        .enumerate()
        .map(|(n, title)| {
            let column = TableColumn::new(title).sortable().resizable();
            let column = if n + 1 == count {
                column.w_fill()
            } else {
                column.w(csv.widths.get(n).copied().unwrap_or(120.0))
            };
            if csv.numeric.get(n) == Some(&true) {
                column.align(Align::End)
            } else {
                column
            }
        })
        .collect();
    let order = csv.order.as_deref();
    let rows = csv.rows;
    let mut drew = false;
    // The columns are wider than the window: the table sits in a horizontal scroll area, in a
    // column as wide as the columns (a resized column changes that width).
    let total: f32 = (0..count)
        .map(|n| {
            widths
                .get(n)
                .copied()
                .filter(|w| *w >= 0.0)
                .or_else(|| csv.widths.get(n).copied())
                .unwrap_or(120.0)
        })
        .sum::<f32>()
        .max(ui.window_size().0 - left)
        + 24.0;
    let mut sort_changed = false;
    ui.scroll().flex_row().fill().children(|ui| {
        ui.column().w(total).h_fill().children(|ui| {
            let table = ui
                .table(&columns, rows)
                .row_height(28)
                .h_fill()
                .selected(&mut selected)
                .sort(&mut sort)
                .column_widths(&mut widths)
                .show(|cells, view| {
                    drew = true;
                    let row = match order {
                        Some(order) if order.len() == rows => order[view] as usize,
                        _ => view,
                    };
                    for col in 0..count {
                        let text = csv.cell(row, col);
            if to_top {
                ui.scroll_to_row(&table.response(), 0);
            }
                        if text.contains('\n') {
                            cells.text(text.replace('\n', " "));
                        } else {
                            cells.text(text);
                        }
                    }
                });
            sort_changed = table.sort_changed();
        });
    });
    files.csv.col_widths = widths;
    files.csv.selected = selected;
    files.csv.sort = sort;
    if drew {
        files.note_drawn();
    }
    if sort_changed {
        files.start_sort();
    }
}

fn markdown_view(ui: &mut Ui<'_>, files: &mut FilesState, width: f32, theme: &Theme) {
    let dark = theme.is_dark();
    let fonts = ui.font_system();
    let measure = |bold: bool, mono: bool, text: &str| {
        let font = match (mono, bold) {
            (true, _) => Font::mono(CODE),
            (false, true) => Font::ui(BODY).bold(),
            (false, false) => Font::ui(BODY),
        };
        fonts.measure(font, text)
    };
    // The rows borrow from the state, so what the loop reports is kept in locals.
    let mut texts: Vec<String> = Vec::new();
    let watching = files.probe.is_some();
    let mut opened: Option<String> = None;
    let mut drew = false;
    let doc = files.md.doc.clone();
    let rows = files.md.rows(width, measure);
    let links = doc.as_ref().map_or(&[][..], |d| &d.links[..]);
    let scroll = files.scroll_to.take();
    let list = ui
        .list(rows.len())
        .row_height(ROW_H)
        .h_fill()
        .show(|ui, index| {
            let Some(row) = rows.get(index) else { return };
            drew = true;
            if watching {
                texts.push(crate::markdown::row_text(row));
            }
            if let Some(key) = row_ui(ui, row, theme, dark) {
                opened = links.get(key as usize).cloned();
            }
        });
    if let Some(row) = scroll {
        ui.scroll_to_row(&list, row);
    }
    if drew {
        files.note_drawn();
    }
    for text in texts {
        files.note_text(&text);
    }
    if let Some(url) = opened {
        crate::platform::open_url(&url);
    }
}

/// Adds the runs of `segs` to a paragraph.
fn runs(t: &mut RichTextUi<'_, '_, u32>, segs: &[Seg]) {
    for seg in segs {
        let mut run = match (seg.link, seg.style.code) {
            (Some(key), _) => t.link(&seg.text, key),
            (None, true) => t.code(&seg.text),
            (None, false) => t.text(&seg.text),
        };
        if seg.style.bold {
            run = run.font_bold();
        }
        if seg.style.italic {
            run = run.italic();
        }
        if seg.style.strike {
            run = run.line_through();
        }
    }
}

fn rgb(hex: u32) -> Color {
    Color::hex(hex)
}

/// Draws one row. Returns the key of a link that was clicked.
fn row_ui(ui: &mut Ui<'_>, row: &Row, theme: &Theme, dark: bool) -> Option<u32> {
    let mut clicked = None;
    match row {
        Row::Gap => {}
        Row::Rule => {
            ui.row()
                .w_fill()
                .h(ROW_H)
                .px(PAD)
                .items_center()
                .children(|ui| {
                    ui.separator();
                });
        }
        Row::Text {
            indent,
            size,
            heading,
            quote,
            marker,
            segs,
        } => {
            ui.row()
                .w_fill()
                .h(ROW_H)
                .pl(PAD + indent)
                .pr(PAD)
                .items_center()
                .children(|ui| {
                    if *quote {
                        ui.column()
                            .w(3)
                            .h(16)
                            .bg(theme.border_strong)
                            .rounded(1)
                            .children(|_| {});
                        ui.row().w(8).children(|_| {});
                    }
                    if let Some(marker) = marker {
                        ui.row().w(22).items_center().children(|ui| {
                            ui.text(marker.as_str()).muted();
                        });
                    }
                    let paragraph = ui
                        .rich_text::<u32>(|t| runs(t, segs))
                        .text_size(*size)
                        .truncate()
                        .w_fill();
                    let paragraph = if *quote { paragraph.muted() } else { paragraph };
                    let _ = heading;
                    clicked = paragraph.clicked_key();
                });
        }
        Row::Code { pieces, edge } => {
            let radius = 6.0;
            ui.row()
                .w_fill()
                .h(ROW_H)
                .px(PAD - 8.0)
                .items_center()
                .children(|ui| {
                    let back = if dark { 0x1f2430 } else { 0xf4f4f5 };
                    let mut block = ui
                        .row()
                        .w_fill()
                        .h(ROW_H)
                        .px(12)
                        .items_center()
                        .bg(rgb(back));
                    block = match edge {
                        Edge::Only => block.rounded(radius),
                        _ => block,
                    };
                    block.children(|ui| {
                        ui.rich_text::<u32>(|t| {
                            for piece in pieces {
                                t.text(&piece.text).mono().text_color(rgb(if dark {
                                    piece.dark
                                } else {
                                    piece.light
                                }));
                            }
                        })
                        .text_size(CODE)
                        .truncate()
                        .w_fill();
                    });
                });
        }
        Row::Table {
            cells,
            widths,
            aligns,
            header,
        } => {
            ui.row()
                .w_fill()
                .h(ROW_H)
                .px(PAD)
                .items_center()
                .children(|ui| {
                    for (n, cell) in cells.iter().enumerate() {
                        let align = aligns
                            .get(n)
                            .copied()
                            .unwrap_or(crate::markdown::Align::Left);
                        let cell_ui = ui
                            .row()
                            .w(widths.get(n).copied().unwrap_or(80.0))
                            .h(ROW_H)
                            .px(8)
                            .items_center()
                            .bg(if *header {
                                theme.muted
                            } else {
                                theme.background
                            });
                        let cell_ui = match align {
                            crate::markdown::Align::Right => cell_ui.justify_end(),
                            crate::markdown::Align::Center => cell_ui.justify_center(),
                            crate::markdown::Align::Left => cell_ui,
                        };
                        cell_ui.children(|ui| {
                            let r = ui.rich_text::<u32>(|t| runs(t, cell)).truncate();
                            if let Some(key) = r.clicked_key() {
                                clicked = Some(key);
                            }
                        });
                    }
                });
        }
        Row::Image(strip) => {
            let (w, h) = strip.size();
            ui.row().w_fill().h(ROW_H).pl(PAD).children(|ui| {
                ui.image(strip).size(w as f32, h as f32).alt("Image");
            });
        }
    }
    clicked
}
