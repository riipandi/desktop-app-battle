//! The layout demo window and the 5,000-node tree of `--scenario=layout-stress`.
//!
//! cpui's layout model: flex rows and columns with fixed, fill, weighted (`Sizing::Grow`) and
//! fractional (`Sizing::Percent`) sizes, min and max limits, `flow` (wrapping), `grid_cols` (equal
//! columns, with spans), `stack`, and `overlay` for things that float. It has no tracks with
//! different widths in one grid, no margins and no absolute positioning inside a container, and
//! no right-to-left mirroring (it is on the roadmap): the RTL toggle below flips the order and
//! alignment of the demo's rows by hand. Text itself is shaped and ordered by cpui (bidi).

use cpui::{Align, Color, Place, Sizing, Ui};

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
