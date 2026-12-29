//! The layout demo window (View > Layout Demo) and the 5,000-node tree of `layout-stress`.
//! Rune has flexbox rows and columns, a CSS-like grid with fractional tracks (`grid_columns`),
//! `min_w` and `max_w`, absolute pins, wrapping text and a real layout direction (`El::dir`), so
//! the right-to-left toggle is one call on the root; nothing is mirrored by hand.

use rune::{
    Color, Cx, Direction, El, GridTrack, ScrollSpec, SharedWindowSpec, Tx, col, el, row, text,
};
use rune_kit::ScrollBar;

use crate::app::{State, window_on_key};
use crate::bench;
use crate::theme::Tokens;
use crate::ui::{button, label, theme_for, title};

/// Nodes (elements) of the `layout-stress` tree.
pub const STRESS_NODES: usize = 5_000;

impl State {
    /// View > Layout Demo: one window at a time.
    pub fn open_layout(&mut self, tx: &mut Tx) {
        if self.layout_open {
            if let Some(w) = &self.layout_window {
                crate::platform::focus(w);
            }
            return;
        }
        self.layout_open = true;
        let spec = SharedWindowSpec::new("layout", "Layout Demo", (900.0, 680.0), layout_view)
            .min_size((480.0, 360.0))
            .chrome(rune::Chrome {
                full_size_content: false,
                ..rune::Chrome::DEFAULT
            })
            .on_key(window_on_key)
            .on_ready(bench::announce_window)
            .on_close(|s: &mut State, _| {
                s.layout_open = false;
                s.layout_window = None;
                s.sync_policy();
            });
        self.layout_window = Some(tx.open_shared_window(spec));
    }
}

fn boxed(t: &Tokens, z: f32, caption: &str) -> El {
    label(t, z, caption.to_string())
        .padding(t.space_sm)
        .radius(t.radius_md)
        .fill(t.surface_alt)
}

pub fn layout_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    let accent = t.accent_or(cx.accent());
    let z = s.zoom;
    let rtl = s.layout_rtl;
    let toggle = button(
        t,
        accent,
        z,
        "layout-rtl",
        if rtl {
            "Left to Right"
        } else {
            "Right to Left"
        },
        true,
    )
    .on_press(|s: &mut State, _: &mut rune::Tx| s.layout_rtl = !s.layout_rtl);

    // Nested rows and columns: three columns, each with a box and a row of two.
    let columns = row()
        .w_full()
        .gap(t.space_md)
        .children(["Sidebar", "Content", "Inspector"].map(|name| {
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(t.space_sm)
                .padding(t.space_sm)
                .border(1.0, t.border)
                .radius(t.radius_md)
                .child(boxed(t, z, name))
                .child(
                    row()
                        .gap(t.space_xs)
                        .child(boxed(t, z, "A").grow(1.0))
                        .child(boxed(t, z, "B").grow(1.0)),
                )
        }));

    // A grid with fractional columns (1fr 2fr 1fr), a cell spanning two tracks and a row-wide cell.
    let grid = el()
        .w_full()
        .grid_columns(&[
            GridTrack::new(0.0, 1.0),
            GridTrack::new(0.0, 2.0),
            GridTrack::new(0.0, 1.0),
        ])
        .gap(t.space_sm)
        .child(boxed(t, z, "1fr"))
        .child(boxed(t, z, "2fr"))
        .child(boxed(t, z, "1fr"))
        .child(boxed(t, z, "Spans two tracks").grid_place(0, 2, 1, 1))
        .child(boxed(t, z, "1fr").grid_place(2, 1, 1, 1));

    // A box with a minimum and a maximum width around wrapping text, and a positioned overlay.
    let paragraph = text(
        "Layout follows flexbox rules: this paragraph wraps inside a box with a minimum and a \
         maximum width, and the box grows with its text.",
    )
    .font(rune::TextStyle::new(t.font_md * z, 400.0))
    .color(t.text)
    .wrap();
    let constrained = col()
        .min_w(160.0)
        .max_w(260.0)
        .padding(t.space_sm)
        .radius(t.radius_md)
        .fill(t.surface_alt)
        .child(paragraph);
    let overlay = el()
        .grow(1.0)
        .h(96.0)
        .radius(t.radius_md)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            label(t, z, "Overlay")
                .px(t.space_sm)
                .radius(t.radius_md)
                .fill(accent)
                .color(Color::WHITE)
                // Pinned to the end edge: the right corner, the left one in right-to-left.
                .pin(None, Some(t.space_sm), Some(t.space_sm), None),
        );
    let bottom = row()
        .w_full()
        .gap(t.space_md)
        .items_start()
        .child(constrained)
        .child(overlay);

    // The demo scrolls when the window is too small for it.
    let content = col()
        .key("layout-demo")
        .w_full()
        .padding(t.space_lg)
        .gap(t.space_lg)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(t.space_md)
                .child(title(t, z, "Layout Demo"))
                .child(el().grow(1.0))
                .child(toggle),
        )
        .child(columns)
        .child(grid)
        .child(bottom);
    col()
        .key("layout-scroll")
        .w_full()
        .h_full()
        .fill(t.background)
        .dir(if rtl { Direction::Rtl } else { Direction::Ltr })
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content)
        .scroll_bar_styled(crate::theme::scrollbar(t, &crate::theme::kit(t, accent)))
}

/// Exactly `nodes` nested flex and grid elements, the same shape in every app: sections (grids of
/// four columns) of cells (a column with two leaves and a row of two leaves), then single leaves to
/// fill the count. Returns the tree and the number of elements built; `first_leaf` is the text of
/// the first leaf (the scenario changes it to relayout one leaf).
pub fn stress_tree(t: &Tokens, nodes: usize, first_leaf: &str) -> (El, usize) {
    let mut count = 1usize;
    let mut number = 0usize;
    let font = rune::TextStyle::new(t.font_sm, 400.0);
    let mut leaf = |count: &mut usize| {
        *count += 1;
        let caption = if number == 0 {
            first_leaf.to_string()
        } else {
            number.to_string()
        };
        number += 1;
        text(caption)
            .font(font)
            .color(t.text)
            .px(4.0)
            .fill(t.surface_alt)
    };
    let mut root = col()
        .key("stress")
        .w_full()
        .gap(2.0)
        .padding(8.0)
        .fill(t.background);
    while count + 7 <= nodes {
        let mut section = el()
            .w_full()
            .grid_columns(&[GridTrack::new(0.0, 1.0); 4])
            .gap(2.0);
        count += 1;
        let mut cells = 0;
        while cells < 8 && count + 6 <= nodes {
            count += 2;
            let inner = row()
                .gap(2.0)
                .child(leaf(&mut count))
                .child(leaf(&mut count));
            section = section.child(
                col()
                    .border(1.0, t.border)
                    .child(leaf(&mut count))
                    .child(leaf(&mut count))
                    .child(inner),
            );
            cells += 1;
        }
        root = root.child(section);
    }
    while count < nodes {
        root = root.child(leaf(&mut count));
    }
    (root, count)
}

/// The stress tree as the main window's content while `layout-stress` runs.
pub struct Stress {
    /// Text of the first leaf: changing it relays out one leaf.
    pub leaf: String,
    /// Elements in the tree (read by the scenario).
    pub nodes: std::cell::Cell<usize>,
}

pub fn stress_view(s: &State, stress: &Stress, t: &Tokens, size: (f32, f32)) -> El {
    // A size change armed by the scenario marks this frame as the one that shows it.
    crate::bench_layout::stress_viewport(size);
    let (tree, count) = stress_tree(t, STRESS_NODES, &stress.leaf);
    stress.nodes.set(count);
    let _ = s;
    col().w_full().h_full().fill(t.background).child(tree)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{ThemeChoice, builtin};

    #[test]
    fn the_stress_tree_has_exactly_the_requested_node_count() {
        let theme = builtin(ThemeChoice::Light, false);
        for nodes in [STRESS_NODES, 49, 7, 1_001] {
            assert_eq!(stress_tree(&theme, nodes, "0").1, nodes);
        }
    }
}
