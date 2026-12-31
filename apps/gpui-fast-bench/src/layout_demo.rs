//! The layout demo window (View > Layout Demo) and the 5,000-node tree of `layout-stress`.
//! GPUI Fast has flexbox and a basic grid (equal columns, spans); no `direction: rtl`, so the
//! right-to-left toggle mirrors rows (`flex_row_reverse`), alignment and the overlay by hand.

use crate::workload::{STRESS_FONT, STRESS_LEAF, STRESS_LINE};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Context, Element, ElementId, FontWeight, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Render, Window, div, prelude::*, px,
};

use crate::fonts::Fonts;
use crate::ui::{Theme, button};

/// Nodes (divs) of the `layout-stress` tree.
pub const STRESS_NODES: usize = 5_000;

pub struct LayoutView {
    rtl: bool,
}

impl LayoutView {
    pub fn new(rtl: bool) -> Self {
        Self { rtl }
    }
}

fn mirrored(rtl: bool) -> gpui::Div {
    let row = div().flex();
    if rtl { row.flex_row_reverse() } else { row }
}

impl Render for LayoutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let fonts = cx.global::<Fonts>().clone();
        let rtl = self.rtl;
        let boxed = move |label: &'static str| {
            div()
                .p(px(theme.spacing_sm))
                .rounded(px(theme.radius_md))
                .bg(theme.surface_alt)
                .child(label)
        };
        let title = |text: &'static str| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(theme.font_lg))
                .child(text)
        };
        let paragraph = "Layout is computed by flexbox rules: this paragraph wraps inside a box \
            with a minimum and a maximum width, and the box grows with its text.";
        div()
            .flex()
            .flex_col()
            .gap(px(theme.spacing_lg))
            .size_full()
            .p(px(theme.spacing_lg))
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(fonts.sans)
            .text_size(px(theme.font_md))
            .when(rtl, |root| root.text_right())
            .child(
                mirrored(rtl)
                    .items_center()
                    .gap(px(theme.spacing_md))
                    .child(title("Layout Demo"))
                    .child(div().flex_1())
                    .child(
                        button(
                            "layout-rtl",
                            if rtl {
                                "Left to Right"
                            } else {
                                "Right to Left"
                            },
                            128.0,
                            1,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rtl = !this.rtl;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                // Nested rows and columns.
                mirrored(rtl)
                    .gap(px(theme.spacing_md))
                    .children((1..=3).map(|column| {
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap(px(theme.spacing_sm))
                            .p(px(theme.spacing_sm))
                            .border_1()
                            .border_color(theme.border)
                            .rounded(px(theme.radius_md))
                            .child(boxed(["Sidebar", "Content", "Inspector"][column - 1]))
                            .child(
                                mirrored(rtl)
                                    .gap(px(theme.spacing_xs))
                                    .child(boxed("A").flex_1())
                                    .child(boxed("B").flex_1()),
                            )
                    })),
            )
            .child(
                // Grid with fractional columns: four equal tracks, items span 1, 2 and 1.
                div()
                    .grid()
                    .grid_cols(4)
                    .gap(px(theme.spacing_sm))
                    .child(boxed("1fr"))
                    .child(boxed("2fr").col_span(2))
                    .child(boxed("1fr"))
                    .child(boxed("2fr").col_span(2))
                    .child(boxed("2fr").col_span(2)),
            )
            .child(
                mirrored(rtl)
                    .gap(px(theme.spacing_md))
                    .items_start()
                    .child(
                        // Minimum and maximum width.
                        div()
                            .min_w(px(160.0))
                            .max_w(px(260.0))
                            .p(px(theme.spacing_sm))
                            .rounded(px(theme.radius_md))
                            .bg(theme.surface_alt)
                            .child(paragraph),
                    )
                    .child(
                        // Absolutely positioned overlay: the corner follows the direction.
                        div()
                            .relative()
                            .flex_1()
                            .h(px(96.0))
                            .rounded(px(theme.radius_md))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                div()
                                    .absolute()
                                    .top(px(theme.spacing_sm))
                                    .when(rtl, |badge| badge.left(px(theme.spacing_sm)))
                                    .when(!rtl, |badge| badge.right(px(theme.spacing_sm)))
                                    .px(px(theme.spacing_sm))
                                    .rounded(px(theme.radius_md))
                                    .bg(theme.accent)
                                    .text_color(gpui::white())
                                    .child("Overlay"),
                            ),
                    ),
            )
    }
}

/// What one frame of the stress tree cost in the framework (see `layout-stress`).
#[derive(Clone, Copy, Debug)]
pub struct FrameMarks {
    /// Building the element tree in `render` (the framework rebuilds it every frame).
    pub build_ms: f64,
    /// From the start of the tree's `request_layout` to the start of its `prepaint`: every
    /// node's layout request plus the layout computation.
    pub layout_ms: f64,
    pub viewport: (f32, f32),
}

/// Shared between the view that builds the tree and the scenario that reads the marks.
#[derive(Default)]
pub struct Probe {
    pub build_ms: Cell<f64>,
    layout_start: Cell<Option<Instant>>,
    pending: Cell<Option<(f64, f64)>>,
    pub frames: RefCell<Vec<FrameMarks>>,
}

/// Wraps the stress tree and timestamps the framework's phases around it.
struct Measured {
    child: AnyElement,
    probe: Rc<Probe>,
}

impl Element for Measured {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.probe.layout_start.set(Some(Instant::now()));
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        if let Some(start) = self.probe.layout_start.take() {
            let size = window.viewport_size();
            self.probe.pending.set(Some((
                start.elapsed().as_secs_f64() * 1000.0,
                f64::from(f32::from(size.width)) * 1e4 + f64::from(f32::from(size.height)),
            )));
        }
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        if let Some((layout_ms, packed)) = self.probe.pending.take() {
            self.probe.frames.borrow_mut().push(FrameMarks {
                build_ms: self.probe.build_ms.get(),
                layout_ms,
                viewport: ((packed / 1e4).floor() as f32, (packed % 1e4) as f32),
            });
        }
    }
}

/// The state of the stress view in the main window.
pub struct Stress {
    pub probe: Rc<Probe>,
    /// Text of the first leaf (`layout-stress` changes it to relayout "one leaf").
    pub leaf: String,
}

impl Stress {
    pub fn new() -> Self {
        Self {
            probe: Rc::default(),
            leaf: STRESS_LEAF[0].into(),
        }
    }

    /// Builds the tree and times the build.
    pub fn render(&self, theme: Theme) -> AnyElement {
        let started = Instant::now();
        let tree = stress_tree(theme, STRESS_NODES, &self.leaf);
        self.probe
            .build_ms
            .set(started.elapsed().as_secs_f64() * 1000.0);
        Measured {
            child: tree,
            probe: self.probe.clone(),
        }
        .into_any_element()
    }
}

/// Exactly `nodes` nested flex and grid nodes: sections (grids of four columns) of cells (a
/// column with two leaves and a row with two more leaves, six nodes), then single leaves to
/// fill the count.
pub fn stress_tree(theme: Theme, nodes: usize, first_leaf: &str) -> AnyElement {
    build_tree(theme, nodes, first_leaf).0.into_any_element()
}

/// The tree and the number of nodes it holds.
fn build_tree(theme: Theme, nodes: usize, first_leaf: &str) -> (gpui::Div, usize) {
    let mut count = 1usize;
    let mut leaf_number = 0usize;
    let mut leaf = |count: &mut usize| {
        *count += 1;
        let text = if leaf_number == 0 {
            first_leaf.to_string()
        } else {
            leaf_number.to_string()
        };
        leaf_number += 1;
        div().px(px(4.0)).bg(theme.surface_alt).child(text)
    };
    let mut root = div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(2.0))
        .p(px(8.0))
        .text_size(px(STRESS_FONT))
        .line_height(px(STRESS_LINE));
    while count + 7 <= nodes {
        let mut section = div().grid().grid_cols(4).gap(px(2.0));
        count += 1;
        let mut cells = 0;
        while cells < 8 && count + 6 <= nodes {
            count += 2;
            let cell = div()
                .flex()
                .flex_col()
                .border_1()
                .border_color(theme.border)
                .child(leaf(&mut count))
                .child(leaf(&mut count));
            let inner = div()
                .flex()
                .gap(px(2.0))
                .child(leaf(&mut count))
                .child(leaf(&mut count));
            section = section.child(cell.child(inner));
            cells += 1;
        }
        root = root.child(section);
    }
    while count < nodes {
        root = root.child(leaf(&mut count));
    }
    (root, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stress_tree_has_exactly_the_requested_node_count() {
        let theme = Theme::from_dark(false);
        for nodes in [STRESS_NODES, 49, 7, 1_001] {
            assert_eq!(build_tree(theme, nodes, "0").1, nodes);
        }
    }
}
