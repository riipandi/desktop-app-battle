//! The data grid of the main window, built from GPUI's list and layout primitives (GPUI 0.2.2
//! ships no table widget): a sticky header row, a `uniform_list` of rows, sorting that runs on
//! the background executor, and column resizing by dragging the header borders.
//!
//! Sorting never moves the rows: it computes a permutation (`MainView::order`) off the UI
//! thread, and the UI swaps one `Vec<u32>` when it is ready.

use std::cmp::Ordering;

use gpui::{
    AnimationExt as _, AnyElement, Context, Div, FontFeatureTag, FontFeatures, FontWeight,
    MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Window, accesskit::Role, div,
    prelude::*, px,
};

use crate::db::Row;
use crate::ui::{MainView, ROW_HEIGHT, Theme};

pub const HEADER_HEIGHT: f32 = 28.0;
pub const MIN_COLUMN_WIDTH: f32 = 40.0;
/// The sparkline column after the five data columns (32 points of `metrics`).
pub const SPARK_WIDTH: f32 = 120.0;
/// Width of the invisible grab area on the right border of every header cell.
const GRAB_WIDTH: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Id,
    Name,
    Category,
    Price,
    CreatedAt,
}

impl Column {
    pub const ALL: [Column; 5] = [
        Column::Id,
        Column::Name,
        Column::Category,
        Column::Price,
        Column::CreatedAt,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn title(self) -> &'static str {
        match self {
            Column::Id => "ID",
            Column::Name => "Name",
            Column::Category => "Category",
            Column::Price => "Price",
            Column::CreatedAt => "Created",
        }
    }

    pub fn is_last(self) -> bool {
        self == Column::CreatedAt
    }

    pub fn right_aligned(self) -> bool {
        matches!(self, Column::Id | Column::Price)
    }
}

/// Initial widths in px (before the zoom factor), in `Column::ALL` order. The last column is
/// flexible: it takes what the others leave and never gets narrower than `LAST_MIN_WIDTH`.
pub const DEFAULT_WIDTHS: [f32; 5] = [80.0, 240.0, 140.0, 110.0, 160.0];
// 80 + 240 + 140 + 110 + this + Trend (120) must fit the 1024 px window beside the 200 px sidebar.
pub(crate) const LAST_MIN_WIDTH: f32 = 132.0;

/// The values of one column, copied out of the rows so a background thread can sort them.
pub enum SortKeys {
    Int(Vec<i64>),
    Float(Vec<f64>),
    Text(Vec<SharedString>),
}

pub fn extract_keys(rows: &[Row], column: Column) -> SortKeys {
    match column {
        Column::Id => SortKeys::Int(rows.iter().map(|row| row.id).collect()),
        Column::Price => SortKeys::Float(rows.iter().map(|row| row.price).collect()),
        Column::Name => SortKeys::Text(rows.iter().map(|row| row.name.clone()).collect()),
        Column::Category => SortKeys::Text(rows.iter().map(|row| row.category.clone()).collect()),
        Column::CreatedAt => {
            SortKeys::Text(rows.iter().map(|row| row.created_at.clone()).collect())
        }
    }
}

/// Row indices in sorted order. Equal keys keep their original order (also when descending).
pub fn sort_order(keys: &SortKeys, ascending: bool) -> Vec<u32> {
    let len = match keys {
        SortKeys::Int(values) => values.len(),
        SortKeys::Float(values) => values.len(),
        SortKeys::Text(values) => values.len(),
    };
    let mut order: Vec<u32> = (0..len as u32).collect();
    let compare = |a: u32, b: u32| -> Ordering {
        let (a, b) = (a as usize, b as usize);
        match keys {
            SortKeys::Int(values) => values[a].cmp(&values[b]),
            SortKeys::Float(values) => values[a].total_cmp(&values[b]),
            SortKeys::Text(values) => values[a].cmp(&values[b]),
        }
    };
    order.sort_by(|&a, &b| {
        let ordering = compare(a, b);
        if ascending {
            ordering
        } else {
            ordering.reverse()
        }
    });
    order
}

/// A column border being dragged.
#[derive(Clone, Copy)]
pub struct ResizeDrag {
    column: Column,
    start_x: f32,
    start_width: f32,
}

impl MainView {
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Index into `rows` of the row shown at `display` (sorting permutes the display).
    pub(crate) fn underlying(&self, display: usize) -> Option<usize> {
        if self.order.is_empty() {
            (display < self.rows.len()).then_some(display)
        } else {
            self.order.get(display).map(|ix| *ix as usize)
        }
    }

    pub(crate) fn row_at(&self, display: usize) -> Option<&Row> {
        self.underlying(display).and_then(|ix| self.rows.get(ix))
    }

    /// New data replaces the grid: drops the sort and the selection.
    pub(crate) fn replace_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.reset_view();
    }

    /// More rows arrive while a result streams in: the sort no longer covers them.
    pub(crate) fn append_rows(&mut self, rows: Vec<Row>) {
        self.rows.extend(rows);
        self.order.clear();
        self.sort = None;
        self.data_version += 1;
    }

    fn reset_view(&mut self) {
        self.order.clear();
        self.sort = None;
        self.selected = None;
        self.data_version += 1;
    }

    pub(crate) fn remove_row(&mut self, display: usize) {
        let Some(underlying) = self.underlying(display) else {
            return;
        };
        self.rows.remove(underlying);
        if !self.order.is_empty() {
            self.order.remove(display);
            for ix in &mut self.order {
                if *ix as usize > underlying {
                    *ix -= 1;
                }
            }
        }
        self.data_version += 1;
    }

    /// Header click: ascending first, descending when the same column is clicked again.
    pub(crate) fn on_header_click(
        &mut self,
        column: Column,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ascending = !matches!(self.sort, Some((current, true)) if current == column);
        self.start_sort(column, ascending, window, cx);
    }

    /// `id` of the selected row (tests).
    #[cfg(test)]
    pub(crate) fn selected_id(&self) -> Option<i64> {
        self.selected
            .and_then(|ix| self.row_at(ix))
            .map(|row| row.id)
    }

    pub(crate) fn column_width(&self, column: Column) -> f32 {
        self.col_widths[column.index()]
    }

    pub(crate) fn set_column_width(&mut self, column: Column, width: f32) {
        self.col_widths[column.index()] = width.max(MIN_COLUMN_WIDTH);
    }

    pub(crate) fn begin_resize(&mut self, column: Column, event: &MouseDownEvent) {
        self.resizing = Some(ResizeDrag {
            column,
            start_x: f32::from(event.position.x),
            start_width: self.column_width(column),
        });
    }

    /// Mouse move over the window: follows the pointer while a border is dragged.
    pub(crate) fn drag_resize(&mut self, event: &MouseMoveEvent, zoom: f32) -> bool {
        let Some(drag) = self.resizing else {
            return false;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was released outside the window.
            self.resizing = None;
            return false;
        }
        let delta = (f32::from(event.position.x) - drag.start_x) / zoom;
        self.set_column_width(drag.column, drag.start_width + delta);
        true
    }

    pub(crate) fn render_header(
        &self,
        theme: Theme,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sort = self.sort;
        div()
            .id("grid-header")
            .flex()
            .flex_none()
            .h(px(HEADER_HEIGHT * zoom))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .text_color(theme.text_muted)
            .text_size(px(theme.font_sm * zoom))
            .font_weight(FontWeight::SEMIBOLD)
            .overflow_hidden()
            .children(Column::ALL.map(|column| {
                let arrow = match sort {
                    Some((sorted, true)) if sorted == column => " \u{25b4}",
                    Some((sorted, false)) if sorted == column => " \u{25be}",
                    _ => "",
                };
                cell(column, self.column_width(column), zoom)
                    .id(("header", column.index()))
                    .role(Role::ColumnHeader)
                    .aria_label(column.title())
                    .relative()
                    .cursor_pointer()
                    .child(format!("{}{arrow}", column.title()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.on_header_click(column, window, cx)
                    }))
                    .when(!column.is_last(), |cell| {
                        cell.child(
                            div()
                                .id(("grab", column.index()))
                                .absolute()
                                .top_0()
                                .right_0()
                                .w(px(GRAB_WIDTH))
                                .h_full()
                                .cursor_col_resize()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                        // Keep the header cell from treating this as a sort click.
                                        cx.stop_propagation();
                                        this.begin_resize(column, event);
                                    }),
                                ),
                        )
                    })
            }))
            .child(
                div()
                    .h_full()
                    .w(px(SPARK_WIDTH * zoom))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px_2()
                    .child("Trend"),
            )
            .into_any_element()
    }

    pub(crate) fn render_row(
        &self,
        ix: usize,
        mono: &SharedString,
        theme: Theme,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = px(ROW_HEIGHT * zoom);
        let Some(row) = self.row_at(ix) else {
            return div().h(height).into_any_element();
        };
        let selected = self.selected == Some(ix);
        let item_id = row.id;
        let id = row.id.to_string();
        let price = row.price_text();
        let created = crate::format::created(&row.created_at);
        let spark = self.metrics.clone();
        let spark_color = crate::charts::series_colors(&theme)[item_id.rem_euclid(4) as usize];
        let base = if ix.is_multiple_of(2) {
            theme.background
        } else {
            theme.surface
        };
        let label = format!(
            "{}, {}, {}, {}, {}",
            row.id, row.name, row.category, price, created
        );
        let row = div()
            .id(ix)
            .role(Role::ListItem)
            .aria_label(label)
            .h(height)
            .w_full()
            .flex()
            .items_center()
            .bg(if ix.is_multiple_of(2) {
                theme.background
            } else {
                theme.surface
            })
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.selected = Some(ix);
                    this.context_menu = None;
                    window.focus(&this.list_focus, cx);
                    cx.notify();
                    if let Some(signal) = this.click_signal.take() {
                        signal.try_send(()).ok();
                    }
                    // Double click opens the item page.
                    if event.click_count() == 2 {
                        this.navigate(crate::router::Route::Item(item_id), window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.press_row(ix, event.position)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.selected = Some(ix);
                    this.context_menu = Some((ix, event.position));
                    cx.notify();
                }),
            )
            .children(Column::ALL.map(|column| {
                let text: SharedString = match column {
                    Column::Id => id.clone().into(),
                    Column::Name => row.name.clone(),
                    Column::Category => row.category.clone(),
                    Column::Price => price.clone().into(),
                    Column::CreatedAt => created.clone().into(),
                };
                cell(column, self.column_width(column), zoom)
                    .when(column == Column::Id, |cell| cell.font_family(mono.clone()))
                    .when(column == Column::Price, tabular)
                    .child(text)
            }))
            .child(
                div().h_full().w(px(SPARK_WIDTH * zoom)).flex_none().child(
                    gpui::canvas(
                        |bounds, _, _| bounds,
                        move |bounds, _, window, _| {
                            if let Some(metrics) = &spark {
                                crate::charts::paint_sparkline(
                                    window,
                                    bounds,
                                    metrics.sparkline(item_id),
                                    spark_color,
                                );
                            }
                        },
                    )
                    .size_full(),
                ),
            );
        if !selected {
            return row.into_any_element();
        }
        // The selection highlight fades in over the fast duration (it starts when this row
        // becomes the selected one, so it follows the keyboard selection).
        let motion = crate::motion::Motion::fast(&theme);
        row.with_animation(("selected", ix), motion.animation(&theme), move |row, t| {
            row.bg(crate::motion::mix(
                base,
                crate::motion::over(base, theme.selection),
                t,
            ))
        })
        .into_any_element()
    }
}

/// Tabular (fixed-width) figures for numbers, where the font has them.
fn tabular(mut element: Div) -> Div {
    element.style().text.font_features = Some(FontFeatures::new([(
        FontFeatureTag::expect_valid(*b"tnum"),
        1,
    )]));
    element
}

/// One header or body cell: fixed width, padding, alignment of the column, text truncated.
fn cell(column: Column, width: f32, zoom: f32) -> Div {
    div()
        .h_full()
        .flex()
        .items_center()
        .pl_2()
        .truncate()
        .when(!column.is_last(), |cell| {
            cell.pr_2().w(px(width * zoom)).flex_none()
        })
        .when(column.is_last(), |cell| {
            cell.flex_1().min_w(px(LAST_MIN_WIDTH * zoom))
        })
        .when(column.right_aligned(), |cell| cell.justify_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::format_row;

    fn rows() -> Vec<Row> {
        [(1, "b", 3.5), (2, "a", 1.25), (3, "c", 3.5), (4, "a", 9.0)]
            .into_iter()
            .map(|(id, name, price)| format_row(id, name, "tools", price, "2024-01-01"))
            .collect()
    }

    #[test]
    fn sort_orders_numbers_and_text_in_both_directions() {
        let rows = rows();
        let price = extract_keys(&rows, Column::Price);
        // ties (ids 1 and 3 at 3.5) keep their original order in both directions
        assert_eq!(sort_order(&price, true), vec![1, 0, 2, 3]);
        assert_eq!(sort_order(&price, false), vec![3, 0, 2, 1]);
        let name = extract_keys(&rows, Column::Name);
        assert_eq!(sort_order(&name, true), vec![1, 3, 0, 2]);
        let id = extract_keys(&rows, Column::Id);
        assert_eq!(sort_order(&id, false), vec![3, 2, 1, 0]);
    }
}
