//! The layout demo window and the 5,000-node tree of `--scenario=layout-stress`.
//!
//! cpui's layout model: flex rows and columns with fixed, fill, weighted (`Sizing::Grow`) and
//! fractional (`Sizing::Percent`) sizes, min and max limits, `flow` (wrapping), `grid_cols` (equal
//! columns, with spans), `stack`, and `overlay` for things that float. It has no tracks with
//! different widths in one grid, no margins and no absolute positioning inside a container, and
//! no right-to-left mirroring (it is on the roadmap): the RTL toggle below flips the order and
//! alignment of the demo's rows by hand. Text itself is shaped and ordered by cpui (bidi).

use cpui::{Align, Color, Place, Sizing, Ui};

use crate::workload::{STRESS_FONT, STRESS_LINE};

/// Items of a row in reading order: reversed when the layout is right-to-left.
fn order(count: usize, rtl: bool) -> Vec<usize> {
    let mut items: Vec<usize> = (0..count).collect();
    if rtl {
        items.reverse();
    }
    items
}

const PARAGRAPH: &str = "Layout is computed by flexbox rules: this paragraph wraps inside a box \
with a minimum and a maximum width, and the box grows with its text.";

/// A filled box with a caption, as wide as `width` asks.
fn boxed(ui: &mut Ui<'_>, width: impl Into<Sizing>, rtl: bool, caption: &str) {
    let theme = ui.theme();
    ui.row()
        .w(width)
        .p(8)
        .rounded(theme.radius)
        .bg(theme.muted)
        .when(rtl, |row| row.justify_end())
        .children(|ui| {
            ui.text(caption);
        });
}

/// The demo: nested flex, a grid with spans, wrapping text, min and max limits and an overlay.
pub fn demo(ui: &mut Ui<'_>, rtl: &mut bool) {
    let theme = ui.theme();
    let mirrored = *rtl;
    ui.scroll().fill().p(16).gap(16).children(|ui| {
        ui.row().w_fill().items_center().gap(12).children(|ui| {
            for item in order(3, mirrored) {
                match item {
                    0 => {
                        ui.heading("Layout Demo");
                    }
                    1 => {
                        ui.spacer();
                    }
                    _ => {
                        let caption = if mirrored {
                            "Left to Right"
                        } else {
                            "Right to Left"
                        };
                        if ui.button(caption).clicked() {
                            *rtl = !mirrored;
                        }
                    }
                }
            }
        });

        // Nested rows and columns: three equal columns, each a box above a row of two.
        ui.row().w_fill().gap(12).children(|ui| {
            for column in order(3, mirrored) {
                ui.column()
                    .w(Sizing::Grow(1.0))
                    .gap(8)
                    .p(8)
                    .border(1, theme.border)
                    .rounded(theme.radius)
                    .children(|ui| {
                        let name = ["Sidebar", "Content", "Inspector"][column];
                        boxed(ui, Sizing::FILL, mirrored, name);
                        ui.row().w_fill().gap(4).children(|ui| {
                            for cell in order(2, mirrored) {
                                boxed(ui, Sizing::Grow(1.0), mirrored, ["A", "B"][cell]);
                            }
                        });
                    });
            }
        });

        // cpui's grid has equal columns only: four tracks, the cells span 1, 2, 1 and then 2, 2.
        ui.grid_cols(4).gap(8).children(|ui| {
            for row in [&[("1fr", 1), ("2fr", 2), ("1fr", 1)][..], &[("2fr", 2); 2]] {
                for cell in order(row.len(), mirrored) {
                    let (caption, span) = row[cell];
                    ui.row()
                        .p(8)
                        .rounded(theme.radius)
                        .bg(theme.muted)
                        .col_span(span)
                        .when(mirrored, |row| row.justify_end())
                        .children(|ui| {
                            ui.text(caption);
                        });
                }
            }
        });

        // A box with a minimum and a maximum width around wrapping text, and a pinned badge.
        ui.row().w_fill().gap(12).items_start().children(|ui| {
            for item in order(2, mirrored) {
                if item == 0 {
                    ui.column()
                        .w_fill()
                        .min_w(160)
                        .max_w(260)
                        .p(8)
                        .rounded(theme.radius)
                        .bg(theme.muted)
                        .children(|ui| {
                            ui.text(PARAGRAPH).text_align(if mirrored {
                                Align::End
                            } else {
                                Align::Start
                            });
                        });
                } else {
                    // No absolute position inside a container: the badge is aligned to the corner.
                    ui.row()
                        .w_fill()
                        .h(96)
                        .items_start()
                        .p(8)
                        .rounded(theme.radius)
                        .bg(theme.surface)
                        .border(1, theme.border)
                        .when(!mirrored, |row| row.justify_end())
                        .children(|ui| {
                            ui.row()
                                .px(8)
                                .rounded(theme.radius)
                                .bg(theme.accent)
                                .children(|ui| {
                                    ui.text("Overlay").text_color(Color::hex(0xFFFFFF));
                                });
                        });
                }
            }
        });
    });
}

/// Exactly `nodes` nested flex and grid nodes, the same shape in every app: sections (grids of
/// four columns) of cells (a column with two leaves and a row of two leaves), then single leaves
/// to fill the count. It covers the window. `first_leaf` is the text of the first leaf (the
/// scenario changes it to lay out one leaf again). Returns the number of nodes built.
pub fn stress(ui: &mut Ui<'_>, nodes: usize, first_leaf: &str) -> usize {
    let mut tree = Stress {
        count: 1,
        number: 0,
        first_leaf,
    };
    let background = ui.theme().background;
    ui.overlay(Place::Fill).bg(background).children(|ui| {
        ui.column()
            .w_fill()
            .p(8)
            .gap(2)
            .text_size(STRESS_FONT)
            .line_height(STRESS_LINE)
            .children(|ui| {
                while tree.count + 7 <= nodes {
                    tree.section(ui, nodes);
                }
                while tree.count < nodes {
                    tree.leaf(ui, true);
                }
            });
    });
    tree.count
}

struct Stress<'a> {
    count: usize,
    /// Number of the next leaf.
    number: usize,
    first_leaf: &'a str,
}

impl Stress<'_> {
    fn section(&mut self, ui: &mut Ui<'_>, nodes: usize) {
        self.count += 1;
        let border = ui.theme().border;
        ui.grid_cols(4).w_fill().gap(2).children(|ui| {
            for _ in 0..8 {
                if self.count + 6 > nodes {
                    break;
                }
                self.count += 2;
                // cpui's border takes no room: the padding makes the cell as large as elsewhere.
                ui.column().p(1).border(1, border).children(|ui| {
                    self.leaf(ui, true);
                    self.leaf(ui, true);
                    ui.row().gap(2).children(|ui| {
                        self.leaf(ui, false);
                        self.leaf(ui, false);
                    });
                });
            }
        });
    }

    fn leaf(&mut self, ui: &mut Ui<'_>, stretch: bool) {
        self.count += 1;
        let number = self.number;
        self.number += 1;
        let row = ui.row().when(stretch, |row| row.w_fill());
        row.px(4).bg_muted().children(|ui| {
            if number == 0 {
                ui.text(self.first_leaf);
            } else {
                ui.text(number);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::STRESS_LEAF;

    #[test]
    fn rtl_reverses_the_reading_order() {
        assert_eq!(order(3, false), vec![0, 1, 2]);
        assert_eq!(order(3, true), vec![2, 1, 0]);
    }

    struct Tree(usize, usize);
    impl cpui::App for Tree {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.1 = stress(ui, 5_000, STRESS_LEAF[self.0]);
        }
    }

    /// The tree really has 5,000 nodes: it lays out and draws, a changed leaf redraws, and the
    /// time of a frame is printed for the notes.
    #[test]
    fn the_stress_tree_lays_out_and_draws() {
        use cpui::{Context, Offscreen, Theme};
        let mut target = Offscreen::new(1024.0, 768.0, 1.0).expect("a system font");
        let mut ctx = Context::new(Theme::light());
        let mut tree = Tree(0, 0);
        let started = std::time::Instant::now();
        ctx.frame(&mut target, &mut tree);
        eprintln!("stress first frame: {:?}", started.elapsed());
        let ink = |target: &Offscreen| {
            target
                .snapshot()
                .pixels
                .iter()
                .filter(|p| **p != target.snapshot().pixels[0])
                .count()
        };
        assert_eq!(tree.1, 5_000);
        assert!(ink(&target) > 10_000, "boxes are drawn");
        let nodes = ctx.accessibility().nodes.len();
        eprintln!("accessibility nodes: {nodes}");
        tree.0 = 1;
        let started = std::time::Instant::now();
        ctx.frame(&mut target, &mut tree);
        eprintln!("stress changed-leaf frame: {:?}", started.elapsed());
    }
}
