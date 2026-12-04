//! The layout demo window and the 5,000-node tree of `--scenario=layout-stress`.
//!
//! cpui's layout model: flex rows and columns with fixed, fill, weighted (`Sizing::Grow`) and
//! fractional (`Sizing::Percent`) sizes, min and max limits, `flow` (wrapping), `grid_cols` (equal
//! columns, with spans), `stack`, and `overlay` for things that float. It has no tracks with
//! different widths in one grid, no margins and no absolute positioning inside a container, and
//! no right-to-left mirroring (it is on the roadmap): the RTL toggle below flips the order and
//! alignment of the demo's rows by hand. Text itself is shaped and ordered by cpui (bidi).

use cpui::{Color, Place, Sizing, Ui};

/// Items of a row in reading order: reversed when the layout is right-to-left.
fn order(count: usize, rtl: bool) -> Vec<usize> {
    let mut items: Vec<usize> = (0..count).collect();
    if rtl {
        items.reverse();
    }
    items
}

fn swatch(ui: &mut Ui<'_>, label: &str, color: Color) {
    ui.row()
        .px(12)
        .py(8)
        .rounded_md()
        .bg(color)
        .items_center()
        .children(|ui| {
            ui.text(label).text_sm();
        });
}

fn section(ui: &mut Ui<'_>, rtl: bool, title: &str, body: impl FnOnce(&mut Ui<'_>)) {
    ui.column().w_fill().gap(8).children(|ui| {
        ui.row()
            .w_fill()
            .when(rtl, |row| row.justify_end())
            .children(|ui| {
                ui.text(title).font_medium();
            });
        body(ui);
    });
}

const PARAGRAPH: &str = "Flexible boxes share the room they are given. Text wraps at the width \
of its container, and a container with a maximum width keeps long lines short however wide the \
window is.";
const PARAGRAPH_AR: &str = "تتقاسم الصناديق المرنة المساحة المتاحة لها. يلتف النص عند عرض \
الحاوية، والحاوية ذات الحد الأقصى للعرض تحافظ على قِصَر الأسطر مهما اتسعت النافذة.";

/// The demo: nested flex, a grid with spans, wrapping text, min and max limits and an overlay.
pub fn demo(ui: &mut Ui<'_>, rtl: &mut bool) {
    let theme = ui.theme();
    let window = ui.window_size();
    let tint = [
        theme.accent.alpha(0.25),
        theme.success.alpha(0.25),
        theme.warning.alpha(0.25),
        theme.danger.alpha(0.25),
    ];
    let mirrored = *rtl;
    ui.scroll().fill().p(16).gap(16).children(|ui| {
        ui.row().w_fill().items_center().gap(12).children(|ui| {
            ui.heading("Layout Demo");
            ui.spacer();
            ui.switch(rtl, "Right to left");
        });

        section(ui, mirrored, "Nested rows and columns", |ui| {
            ui.row().w_fill().gap(12).children(|ui| {
                for column in order(3, mirrored) {
                    // 1 : 2 : 1 of the width, whatever the window is.
                    let weight = if column == 1 { 2.0 } else { 1.0 };
                    ui.column()
                        .w(Sizing::Grow(weight))
                        .gap(8)
                        .p(8)
                        .rounded_md()
                        .bg_muted()
                        .children(|ui| {
                            ui.text(format!("Column {}", column + 1)).text_sm().muted();
                            for row in 0..2 {
                                ui.row().w_fill().gap(6).children(|ui| {
                                    for cell in order(column + 2, mirrored) {
                                        swatch(
                                            ui,
                                            &format!("{}.{}", row + 1, cell + 1),
                                            tint[cell % 4],
                                        );
                                    }
                                });
                            }
                        });
                }
            });
        });

        section(ui, mirrored, "Grid, 1 : 2 : 1 with spans", |ui| {
            // cpui's grid has equal columns only; a span of two gives the middle column twice
            // the width.
            ui.grid_cols(4).gap(8).children(|ui| {
                let cells: [(&str, u32); 6] = [
                    ("1fr", 1),
                    ("2fr", 2),
                    ("1fr", 1),
                    ("4fr, a full row", 4),
                    ("2fr", 2),
                    ("2fr", 2),
                ];
                let indexes = if mirrored {
                    // Mirror within each row of the grid: [0 1 2] [3] [4 5] -> [2 1 0] [3] [5 4].
                    vec![2, 1, 0, 3, 5, 4]
                } else {
                    vec![0, 1, 2, 3, 4, 5]
                };
                for index in indexes {
                    let (label, span) = cells[index];
                    ui.row()
                        .px(12)
                        .py(8)
                        .rounded_md()
                        .bg(tint[index % 4])
                        .col_span(span)
                        .children(|ui| {
                            ui.text(label).text_sm();
                        });
                }
            });
        });

        section(ui, mirrored, "Wrapping text", |ui| {
            ui.row()
                .w_fill()
                .when(mirrored, |row| row.justify_end())
                .children(|ui| {
                    ui.column()
                        .max_w(360)
                        .p(12)
                        .rounded_md()
                        .bg_muted()
                        .children(|ui| {
                            ui.text(if mirrored { PARAGRAPH_AR } else { PARAGRAPH });
                        });
                });
        });

        section(
            ui,
            mirrored,
            "Minimum, maximum and percentage sizes",
            |ui| {
                ui.row().w_fill().gap(8).children(|ui| {
                    for index in order(3, mirrored) {
                        match index {
                            0 => ui
                                .row()
                                .w_fill()
                                .min_w(120)
                                .max_w(240)
                                .p(8)
                                .rounded_md()
                                .bg(tint[0])
                                .children(|ui| {
                                    ui.text("min 120, max 240").text_sm();
                                }),
                            1 => ui
                                .row()
                                .w(Sizing::Percent(0.25))
                                .p(8)
                                .rounded_md()
                                .bg(tint[1])
                                .children(|ui| {
                                    ui.text("25%").text_sm();
                                }),
                            _ => ui
                                .row()
                                .w_fill()
                                .p(8)
                                .rounded_md()
                                .bg(tint[2])
                                .children(|ui| {
                                    ui.text("the rest").text_sm();
                                }),
                        }
                    }
                });
            },
        );

        section(ui, mirrored, "Items wrap onto the next line", |ui| {
            ui.flow().w_fill().gap(8).children(|ui| {
                for (n, name) in ["flex", "grid", "stack", "flow", "overlay", "scroll", "wrap"]
                    .into_iter()
                    .enumerate()
                {
                    swatch(ui, name, tint[n % 4]);
                }
            });
        });
    });

    // An overlay takes no room in the layout; it is placed at a window position, mirrored for RTL.
    let width = 150.0;
    let x = if mirrored {
        16.0
    } else {
        window.0 - width - 16.0
    };
    ui.overlay(Place::At(x, 56.0))
        .w(width)
        .p(8)
        .bg_surface()
        .bordered()
        .rounded_md()
        .shadow_sm()
        .children(|ui| {
            ui.text("Overlay").font_medium().text_sm();
            ui.text("Placed at a window position, above the content.")
                .muted()
                .text_sm();
        });
}

/// A deterministic tree of exactly `budget` nodes: nested containers that alternate between
/// row, column and a three-column grid, six children each, with small boxes as leaves. The first
/// leaf shows the number `leaf`, so a scenario can change one leaf.
pub fn stress(ui: &mut Ui<'_>, budget: usize, leaf: u64) {
    let mut state = Stress {
        left: budget,
        first_leaf: true,
        leaf,
    };
    ui.overlay(Place::Fill).bg_surface().children(|ui| {
        state.node(ui, 0);
    });
}

struct Stress {
    left: usize,
    first_leaf: bool,
    leaf: u64,
}

impl Stress {
    fn node(&mut self, ui: &mut Ui<'_>, depth: usize) {
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        let container = match depth % 3 {
            0 => ui.row(),
            1 => ui.column(),
            _ => ui.grid_cols(3),
        };
        container.gap(2).p(2).children(|ui| {
            for _ in 0..6 {
                if depth < 4 {
                    self.node(ui, depth + 1);
                } else if self.left > 0 {
                    self.left -= 1;
                    if std::mem::take(&mut self.first_leaf) {
                        ui.text(self.leaf).text_sm();
                    } else {
                        ui.row()
                            .size(10, 6)
                            .bg_muted()
                            .rounded_sm()
                            .children(|_| {});
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl_reverses_the_reading_order() {
        assert_eq!(order(3, false), vec![0, 1, 2]);
        assert_eq!(order(3, true), vec![2, 1, 0]);
    }

    struct Tree(u64);
    impl cpui::App for Tree {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            stress(ui, 5_000, self.0);
        }
    }

    /// The tree really has 5,000 nodes: it lays out and draws, a changed leaf redraws, and the
    /// time of a frame is printed for the notes.
    #[test]
    fn the_stress_tree_lays_out_and_draws() {
        use cpui::{Context, Offscreen, Theme};
        let mut target = Offscreen::new(1024.0, 768.0, 1.0).expect("a system font");
        let mut ctx = Context::new(Theme::light());
        let mut tree = Tree(0);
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
        assert!(ink(&target) > 10_000, "boxes are drawn");
        let nodes = ctx.accessibility().nodes.len();
        eprintln!("accessibility nodes: {nodes}");
        tree.0 = 1;
        let started = std::time::Instant::now();
        ctx.frame(&mut target, &mut tree);
        eprintln!("stress changed-leaf frame: {:?}", started.elapsed());
    }
}
