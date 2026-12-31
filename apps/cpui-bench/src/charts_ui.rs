//! The Charts window: a live line chart, a bar chart, a scatter plot with hover, pan and zoom,
//! and the sparkline cell of the data grid. cpui has no chart widget, so the three charts are
//! custom areas painted through `App::paint` with `Frame` (strokes, rectangles, text); the
//! sparklines use the `Painter` of `ui.canvas`.
//!
//! cpui has no gradient and no concave polygon, so the charts are lines, dots and bars, and no
//! trackpad pinch event, so zoom is Cmd + scroll, the buttons, or the scenario.

use std::time::Instant;

use cpui::{Color, Font, Frame, IconName, Place, Rect, Sizing, Stroke, Ui};

use crate::app::thousands;
use crate::charts::{
    CATEGORIES, ChartsState, DOMAIN, HISTORY, POINTS_PER_S, Palette, SERIES, Scene, View,
};
use crate::workload::PLOT_HEIGHT;

/// Tags of the custom areas (`App::paint` receives them).
pub const TAG_LINE: u32 = 200;
pub const TAG_BARS: u32 = 201;
pub const TAG_SCATTER: u32 = 202;
pub const TAG_TOOLTIP: u32 = 203;

const PAD: f32 = 16.0;
/// Segments per `Frame::stroke` call (see the research note: one call per series was slower).
const CHUNK: usize = 200;
/// The plot is 190 px: this and `TOP` + `BOTTOM` around it.
const LINE_HEIGHT: f32 = 206.0;
/// The least height of the bar chart and the scatter plot (with their titles); they grow with the window.
const PANEL_MIN: f32 = 190.0;
const BARS_WIDTH: f32 = 300.0;
/// Height of a bar row, and of the bars.
const BAR_ROW: f32 = 22.0;
const BARS_HEIGHT: f32 = BAR_ROW * CATEGORIES as f32;
/// Padding inside a panel (and between the panels).
const INSET: f32 = 12.0;
const ABOVE_PLOT: f32 = 204.0;
/// Space inside a chart's rectangle for the axis labels.
const LEFT: f32 = 32.0;
const TOP: f32 = 8.0;
const BOTTOM: f32 = 8.0;
/// A point this close to the pointer (px) is the hovered one.
const HOVER_RADIUS: f32 = 8.0;
/// How much one point of scroll with Cmd held zooms (up zooms in, as in the other apps).
const ZOOM_PER_SCROLL: f32 = 0.004;

fn line_plot(rect: Rect) -> Rect {
    Rect::new(
        rect.x + LEFT,
        rect.y + TOP,
        (rect.w - LEFT).max(1.0),
        (rect.h - TOP - BOTTOM).max(1.0),
    )
}

/// The window: a header, the live chart, and the bar chart next to the scatter plot. `left` is
/// the width left of it in the window (the sidebar, when the charts replace a page).
pub fn show(ui: &mut Ui<'_>, charts: &mut ChartsState, left: f32) {
    charts.set_waker(ui.waker());
    charts.reduce_motion = crate::platform::reduce_motion();
    charts.ensure_window_data();
    charts.touch();
    let theme = ui.theme();
    charts.palette = Some(Palette::of(&theme));
    let palette = Palette::of(&theme);
    handle_input(ui, charts);
    if charts.growing() {
        ui.request_repaint();
    }
    let scene = charts.scene;
    // The live chart moves with every new point.
    if scene != Some(Scene::Scatter) {
        ui.request_repaint();
    }
    let _ = left;
    let status = match (&charts.error, charts.live_ready()) {
        (Some(error), _) => format!("Could not read the data: {error}"),
        (None, false) => "Loading\u{2026}".to_string(),
        (None, true) => format!(
            "{SERIES} series \u{b7} {} points each \u{b7} {POINTS_PER_S:.0} points per second",
            thousands(HISTORY)
        ),
    };
    // The lower panels fill the window: less the live panel, the gaps, and their own padding,
    // title and buttons.
    let (line, panel) = match scene {
        Some(_) => (PLOT_HEIGHT + TOP + BOTTOM, PLOT_HEIGHT),
        None => (
            LINE_HEIGHT,
            (ui.window_size().1 - ABOVE_PLOT - LINE_HEIGHT).max(PANEL_MIN),
        ),
    };
    // The bars and the scatter plot repaint only when what they show changes; the live chart
    // repaints every frame.
    let theme_bits = u64::from(theme.is_dark());
    let scatter_rev = revision(&[
        u64::from(charts.view.x0.to_bits()),
        u64::from(charts.view.x1.to_bits()),
        u64::from(charts.view.y0.to_bits()),
        u64::from(charts.view.y1.to_bits()),
        charts.scatter.as_ref().map_or(0, |d| d.xs.len() as u64),
        theme_bits,
    ]);
    let bars_rev = revision(&[
        u64::from(charts.bar_growth().to_bits()),
        charts.bars.len() as u64,
        theme_bits,
    ]);
    let zoom = DOMAIN / charts.view.width();
    let mut reload = false;
    let mut zoom_step: Option<f32> = None;
    let mut reset = false;
    ui.column().fill().p(PAD).gap(INSET).children(|ui| {
        if scene != Some(Scene::Scatter) {
            panel_box(
                ui,
                (Sizing::FILL, false),
                &theme,
                "Live Metrics",
                &status,
                |ui| {
                    ui.row().gap(12).items_center().children(|ui| {
                        for (n, color) in palette.series.iter().enumerate() {
                            ui.row().gap(4).items_center().children(|ui| {
                                ui.column().w(8).h(8).bg(*color).rounded(4).children(|_| {});
                                ui.text(format_args!("Series {}", n + 1)).muted().text_sm();
                            });
                        }
                    });
                    ui.custom_area(TAG_LINE, Sizing::FILL, line);
                },
            );
        }
        if scene == Some(Scene::Live) {
            return;
        }
        ui.row()
            .w_fill()
            .when(scene.is_none(), |row| row.h_fill())
            .gap(INSET)
            .items_start()
            .children(|ui| {
                if scene.is_none() {
                    panel_box(
                        ui,
                        (Sizing::Fixed(BARS_WIDTH), true),
                        &theme,
                        "Items per Category",
                        "",
                        |ui| {
                            ui.custom_area(TAG_BARS, Sizing::FILL, BARS_HEIGHT)
                                .revision(bars_rev);
                            if ui.button("Reload").clicked() {
                                reload = true;
                            }
                        },
                    );
                }
                let caption = format!(
                    "{} points \u{b7} {zoom:.1}\u{d7}",
                    thousands(charts.scatter.as_ref().map_or(0, |d| d.xs.len()))
                );
                panel_box(
                    ui,
                    (Sizing::FILL, scene.is_none()),
                    &theme,
                    "Scatter",
                    &caption,
                    |ui| {
                        ui.custom_area(TAG_SCATTER, Sizing::FILL, panel)
                            .revision(scatter_rev);
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            if ui
                                .button("Reset View")
                                .disabled(charts.view == View::FULL)
                                .clicked()
                            {
                                reset = true;
                            }
                            ui.text("Scroll or drag to pan, Cmd-scroll to zoom.")
                                .muted()
                                .text_sm();
                            ui.spacer();
                            // cpui reports no trackpad pinch, so zoom has buttons too.
                            for (name, icon, step) in [
                                ("Zoom Out", IconName::Minus, 2.0),
                                ("Zoom In", IconName::Plus, 0.5),
                            ] {
                                if ui
                                    .button(name)
                                    .icon(icon)
                                    .icon_only()
                                    .tooltip(name)
                                    .clicked()
                                {
                                    zoom_step = Some(step);
                                }
                            }
                        });
                    },
                );
            });
    });
    hover_card(ui, charts, &theme);
    if reload {
        charts.reload_bars();
    }
    if let Some(factor) = zoom_step {
        charts.view.zoom(factor, (DOMAIN / 2.0, DOMAIN / 2.0));
    }
    if reset {
        charts.view = View::FULL;
    }
}

/// One chart in a bordered box (as tall as its row if `fill`): the title, a caption at the
/// right, and `body`. The titles are bold: the app embeds no semibold face.
fn panel_box(
    ui: &mut Ui<'_>,
    (width, fill): (Sizing, bool),
    theme: &cpui::Theme,
    title: &str,
    caption: &str,
    body: impl FnOnce(&mut Ui<'_>),
) {
    ui.column()
        .w(width)
        .when(fill, |panel| panel.h_fill())
        .p(INSET)
        .gap(8)
        .bg(theme.surface)
        .border(1, theme.border)
        .rounded(theme.radius)
        .children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text(title).font_weight(cpui::FontWeight::BOLD);
                ui.spacer();
                ui.text(caption).muted().text_sm();
            });
            body(ui);
        });
}

/// The ring around the hovered point and the tooltip card, as cpui overlays (layers above the
/// page) so that moving between points does not repaint the 100,000 dots under them.
fn hover_card(ui: &mut Ui<'_>, charts: &ChartsState, theme: &cpui::Theme) {
    let (Some(i), Some(data), Some(rect)) = (charts.hover, &charts.scatter, charts.rects[2]) else {
        return;
    };
    let plot = rect;
    let (sx, sy) = charts.view.to_screen(plot, data.xs[i], data.ys[i]);
    let name = data
        .names
        .get(data.cats[i] as usize)
        .map_or("", String::as_str);
    let head = format!("#{} \u{b7} {name}", thousands(i + 1));
    let tail = format!("x {:.2}, y {:.2}", data.xs[i], data.ys[i]);
    let fonts = ui.font_system();
    let width = fonts
        .measure(Font::ui(theme.font_size), &head)
        .max(fonts.measure(Font::ui(theme.font_size_sm), &tail))
        + 20.0;
    let x = if sx + 12.0 + width > plot.x + plot.w {
        sx - 12.0 - width
    } else {
        sx + 12.0
    };
    ui.overlay(Place::At(sx - 6.0, sy - 6.0))
        .w(12)
        .h(12)
        .border(2, theme.foreground)
        .rounded(6)
        .children(|_| {});
    ui.overlay(Place::At(x, sy - 22.0))
        .px(10)
        .py(6)
        .gap(2)
        .bg(theme.tooltip)
        .rounded(6)
        .children(|ui| {
            ui.text(head.as_str()).text_color(theme.tooltip_foreground);
            ui.text(tail.as_str())
                .text_sm()
                .text_color(theme.tooltip_foreground);
            ui.custom_area(TAG_TOOLTIP, 1, 1);
        });
}

/// A number that changes when any of `parts` does (FNV-1a), for `CustomArea::revision`.
fn revision(parts: &[u64]) -> u64 {
    parts.iter().fold(0xcbf2_9ce4_8422_2325, |hash, part| {
        (hash ^ part).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Hover, drag and scroll on the scatter plot, using the rectangle of its last paint.
fn handle_input(ui: &Ui<'_>, charts: &mut ChartsState) {
    let input = ui.input();
    let pointer = charts.pointer_override.or(input.pointer);
    charts.pointer = pointer;
    let Some(rect) = charts.rects[2] else {
        charts.hover = None;
        return;
    };
    let plot = rect;
    let inside = pointer.filter(|(x, y)| {
        *x >= plot.x && *x <= plot.x + plot.w && *y >= plot.y && *y <= plot.y + plot.h
    });
    // Drag pans: the data under the pointer follows it.
    if charts.pointer_override.is_none() {
        match (input.pressed, input.down, inside, charts.dragging) {
            (true, _, Some(at), _) => charts.dragging = Some(at),
            (_, true, _, Some(from)) => {
                if let Some(at) = pointer {
                    let (dx, dy) = (at.0 - from.0, at.1 - from.1);
                    let view = charts.view;
                    charts
                        .view
                        .pan(-dx / plot.w * view.width(), dy / plot.h * view.height());
                    charts.dragging = Some(at);
                }
            }
            _ => charts.dragging = None,
        }
        if let Some(at) = inside {
            if input.command && input.scroll != 0.0 {
                let about = charts.view.to_data(plot, at.0, at.1);
                charts
                    .view
                    .zoom((input.scroll * ZOOM_PER_SCROLL).exp(), about);
            } else if input.scroll != 0.0 || input.scroll_x != 0.0 {
                let view = charts.view;
                charts.view.pan(
                    -input.scroll_x / plot.w * view.width(),
                    input.scroll / plot.h * view.height(),
                );
            }
        }
    }
    charts.hover = match (inside, charts.dragging) {
        (Some(at), None) => charts.nearest(plot, at, HOVER_RADIUS),
        _ => None,
    };
}

/// The sparkline cell of the data grid (docs/design.md): a 1.5 px polyline of 32 points scaled to
/// their own range, inset 4 px inside the 120 px column.
pub fn sparkline(ui: &mut Ui<'_>, points: Option<&[f32]>, color: Color) {
    const INSET: f32 = 4.0;
    const WIDTH: f32 = 120.0 - 2.0 * INSET;
    const HEIGHT: f32 = 28.0;
    ui.canvas(WIDTH, HEIGHT).paint(|p| {
        let Some(points) = points else { return };
        let (min, max) = points
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let range = (max - min).max(f32::EPSILON);
        let step = WIDTH / (points.len().max(2) - 1) as f32;
        let at = |n: usize, v: f32| {
            (
                n as f32 * step,
                HEIGHT - INSET - (v - min) / range * (HEIGHT - 2.0 * INSET),
            )
        };
        for (n, pair) in points.windows(2).enumerate() {
            p.line(at(n, pair[0]), at(n + 1, pair[1]), 1.5, color);
        }
    });
}

// ---- painting -------------------------------------------------------------------------------

/// `now` is the time of this paint; the probe's mark moves to the present of the frame later.
pub fn paint(charts: &mut ChartsState, tag: u32, frame: &mut Frame<'_>, rect: Rect, now: Instant) {
    let Some(palette) = charts.palette else {
        return;
    };
    charts.note_drawn();
    match tag {
        TAG_LINE => {
            charts.rects[0] = Some(rect);
            line_chart(charts, &palette, frame, rect);
        }
        TAG_BARS => {
            charts.rects[1] = Some(rect);
            bar_chart(charts, &palette, frame, rect);
        }
        TAG_SCATTER => {
            charts.rects[2] = Some(rect);
            scatter_plot(charts, &palette, frame, rect);
        }
        TAG_TOOLTIP => {
            // The tooltip card is a cpui overlay; this 1 px area inside it is painted with it, so
            // this is the frame that shows it.
            if let Some(probe) = &mut charts.probe {
                probe.visible.get_or_insert(now);
            }
        }
        _ => {}
    }
}

fn label(frame: &mut Frame<'_>, palette: &Palette, at: (f32, f32), text: &str, clip: Rect) {
    frame.text(Font::ui(11.0), at, text, palette.muted, clip);
}

fn gridlines(frame: &mut Frame<'_>, palette: &Palette, plot: Rect, rows: u32, clip: Rect) {
    let lines: Vec<Stroke> = (0..=rows)
        .map(|n| {
            let y = plot.y + plot.h * n as f32 / rows as f32;
            Stroke::Line(plot.x, y, plot.x + plot.w, y)
        })
        .collect();
    frame.stroke(&lines, 1.0, palette.grid, clip);
}

fn line_chart(charts: &mut ChartsState, palette: &Palette, frame: &mut Frame<'_>, rect: Rect) {
    let plot = line_plot(rect);
    gridlines(frame, palette, plot, 4, rect);
    if charts.live.iter().all(|series| series.is_empty()) {
        label(
            frame,
            palette,
            (plot.x, plot.y + 14.0),
            "Loading\u{2026}",
            rect,
        );
        return;
    }
    // A fixed 0 to 100 scale, the range of the data, so the axis does not move.
    let (lo, hi) = (0.0, DOMAIN);
    for n in 0..=4 {
        let value = hi - (hi - lo) * n as f32 / 4.0;
        let y = plot.y + plot.h * n as f32 / 4.0;
        label(
            frame,
            palette,
            (rect.x, y + 4.0),
            &format!("{value:.0}"),
            rect,
        );
    }
    let step = plot.w / (HISTORY - 1) as f32;
    let mut strokes = std::mem::take(&mut charts.scratch);
    for (series, color) in charts.live.iter().zip(palette.series) {
        strokes.clear();
        let count = series.len();
        // The newest point sits at the right edge; the line grows from there to the left.
        let point = |i: usize, value: &f32| {
            (
                plot.x + plot.w - (count - 1 - i) as f32 * step,
                plot.y + plot.h - (value - lo) / (hi - lo) * plot.h,
            )
        };
        if charts.decimate {
            decimate(
                series.iter().enumerate().map(|(i, v)| point(i, v)),
                plot.x,
                &mut strokes,
            );
        } else {
            let mut previous: Option<(f32, f32)> = None;
            for (i, value) in series.iter().enumerate() {
                let (x, y) = point(i, value);
                if let Some((px, py)) = previous {
                    strokes.push(Stroke::Line(px, py, x, y));
                }
                previous = Some((x, y));
            }
        }
        for chunk in strokes.chunks(CHUNK) {
            frame.stroke(chunk, 1.5, color, plot);
        }
    }
    charts.scratch = strokes;
}

/// One vertical min-to-max segment per pixel column, joined by a segment from the last point of a
/// column to the first of the next: the same picture as the full polyline with at most two
/// segments per column instead of one per point.
fn decimate(points: impl Iterator<Item = (f32, f32)>, left: f32, out: &mut Vec<Stroke>) {
    let mut column = i64::MIN;
    let (mut first, mut last, mut low, mut high) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut previous: Option<(f32, f32)> = None;
    let mut flush = |column: i64, first: f32, last: f32, low: f32, high: f32| {
        let x = left + column as f32 + 0.5;
        if let Some((px, py)) = previous {
            out.push(Stroke::Line(px, py, x, first));
        }
        if high - low > 0.3 {
            out.push(Stroke::Line(x, low, x, high));
        }
        previous = Some((x, last));
    };
    for (x, y) in points {
        let c = (x - left).floor() as i64;
        if c != column {
            if column != i64::MIN {
                flush(column, first, last, low, high);
            }
            (column, first, low, high) = (c, y, y, y);
        }
        last = y;
        low = low.min(y);
        high = high.max(y);
    }
    if column != i64::MIN {
        flush(column, first, last, low, high);
    }
}

fn bar_chart(charts: &ChartsState, palette: &Palette, frame: &mut Frame<'_>, rect: Rect) {
    if charts.bars.is_empty() {
        label(
            frame,
            palette,
            (rect.x, rect.y + 16.0),
            "Loading\u{2026}",
            rect,
        );
        return;
    }
    let max = charts
        .bars
        .iter()
        .map(|(_, n)| *n)
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let growth = charts.bar_growth();
    let (name_w, value_w) = (74.0, 52.0);
    let room = (rect.w - name_w - value_w).max(10.0);
    let row = (rect.h / charts.bars.len() as f32).min(28.0);
    for (n, (name, count)) in charts.bars.iter().enumerate() {
        let y = rect.y + n as f32 * row;
        frame.text(
            Font::ui(12.0),
            (rect.x, y + row * 0.62),
            name,
            palette.muted,
            rect,
        );
        let width = (*count as f32 / max * room * growth).max(0.0);
        let bar = Rect::new(rect.x + name_w, y + 4.0, width, row - 8.0);
        if bar.w > 0.5 {
            frame.rounded(bar, 3.0, palette.series[0]);
        }
        let shown = (*count as f32 * growth).round() as usize;
        frame.text(
            Font::ui(11.0),
            (bar.x + width + 6.0, y + row * 0.62),
            &thousands(shown),
            palette.muted,
            rect,
        );
    }
}

fn scatter_plot(charts: &mut ChartsState, palette: &Palette, frame: &mut Frame<'_>, rect: Rect) {
    let plot = rect;
    frame.rect(plot, palette.surface);
    let Some(data) = charts.scatter.clone() else {
        label(
            frame,
            palette,
            (plot.x + 8.0, plot.y + 20.0),
            "Loading\u{2026}",
            rect,
        );
        return;
    };
    let view = charts.view;
    for (i, (&x, &y)) in data.xs.iter().zip(&data.ys).enumerate() {
        let (sx, sy) = view.to_screen(plot, x, y);
        if sx >= plot.x && sx <= plot.x + plot.w && sy >= plot.y && sy <= plot.y + plot.h {
            let color = palette.categories[data.cats[i] as usize % CATEGORIES];
            frame.rect_clipped(Rect::new(sx - 1.0, sy - 1.0, 2.0, 2.0), 0.0, color, plot);
        }
    }
}
