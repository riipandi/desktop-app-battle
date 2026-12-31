//! Views, built to docs/design.md: sizes and colors from the theme tokens (`theme.rs`), labels word
//! for word, every state designed (empty, loading, loaded, error, disabled).

use std::borrow::Cow;
use std::time::Instant;

use rune::{
    Align, Color, Cx, El, Family, FileDialogOptions, IntoTextStr, ScrollSpec, SystemMaterial,
    TextStyle, Tx, col, el, row, text, text_input,
};
use rune_kit::{Cell as GridCell, ScrollBar, SidebarRow, SortDir, Table, TableColumn, TableStyle};

use crate::app::{CHILD_BAR_H, ErrorKind, MAX_CHILDREN, State, TITLEBAR_H, search_changed};
use crate::db::Row;
use crate::router::Route;
use crate::swipe::Step;
use crate::theme::{self, Theme, Tokens};

// ---- formatting (design.md "Formatting") --------------------------------------------------

/// `100000` as `100,000`.
pub fn fmt_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Under 1 s in ms, otherwise seconds with one decimal: `59 ms`, `1.4 s`.
pub fn fmt_duration(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.1} s", ms / 1000.0)
    }
}

// ---- small building blocks ----------------------------------------------------------------

/// The tokens this window paints with (View > Theme, a theme file, or the OS settings).
pub(crate) fn theme_for(s: &State, cx: &Cx<State>) -> Theme {
    s.resolve_theme(cx.system_dark(), cx.system_increased_contrast())
}

fn font(t: &Tokens, z: f32, size: f32, weight: f32) -> TextStyle {
    let _ = t;
    TextStyle::new(size * z, weight)
}

/// Body text: Allo Regular, `font_size.md`.
pub(crate) fn label(t: &Tokens, z: f32, content: impl IntoTextStr) -> El {
    text(content)
        .font(font(t, z, t.font_md, 400.0))
        .color(t.text)
}

/// Secondary text: `font_size.sm`, `text_muted`.
pub(crate) fn muted(t: &Tokens, z: f32, content: impl IntoTextStr) -> El {
    text(content)
        .font(font(t, z, t.font_sm, 400.0))
        .color(t.text_muted)
}

/// Titles: Allo SemiBold, `font_size.lg`.
pub(crate) fn title(t: &Tokens, z: f32, content: impl IntoTextStr) -> El {
    text(content)
        .font(font(t, z, t.font_lg, 600.0))
        .color(t.text)
}

/// A push button: `radius.md`, `spacing.md` side padding, accent focus ring (2 px), a label for
/// VoiceOver. A disabled one is dimmed, skips Tab and has no press handler (the caller adds the
/// handler only when enabled).
pub(crate) fn button(
    t: &Tokens,
    accent: Color,
    z: f32,
    key: &'static str,
    caption: &str,
    enabled: bool,
) -> El {
    button_with(t, accent, z, key, caption, enabled, None)
}

/// A button whose work is running: the label becomes a spinner and `loading` (docs/design.md
/// "Motion", long-running button). The accessible name stays `caption`.
pub(crate) fn busy_button(
    t: &Tokens,
    accent: Color,
    z: f32,
    key: &'static str,
    caption: &str,
    loading: &str,
    busy: bool,
) -> El {
    button_with(t, accent, z, key, caption, !busy, busy.then_some(loading))
}

fn button_with(
    t: &Tokens,
    accent: Color,
    z: f32,
    key: &'static str,
    caption: &str,
    enabled: bool,
    loading: Option<&str>,
) -> El {
    let m = &t.motion;
    let ink = if enabled { t.text } else { t.text_muted };
    let face = text(loading.unwrap_or(caption).to_string())
        .font(font(t, z, t.font_md, 500.0))
        .color(ink);
    let content = match loading {
        Some(_) => rune::row()
            .items_center()
            .gap(t.space_sm)
            .child(
                rune_kit::Spinner::new()
                    .size(14.0)
                    .color(t.text_muted)
                    .build(&theme::kit(t, accent)),
            )
            .child(face),
        None => rune::row().items_center().child(face),
    };
    let b = el()
        .key(key)
        .role("button")
        .label(caption)
        .h(28.0 * z)
        .px(t.space_md)
        .radius(t.radius_md)
        .center()
        .fill(t.surface_alt)
        // Disabled to enabled fades from 40% to 100% on `fast_ms`.
        .opacity(if enabled { 1.0 } else { 0.4 })
        .opacity_motion(m.fast())
        .child(content);
    if enabled {
        b.focusable(true)
            .hover_fill(t.border)
            .hover_motion(m.fast(), m.fast())
            // The press scales to `press_scale` and darkens.
            .press_scale(m.press_scale)
            .press_brightness(0.92)
            .press_motion(m.fast(), m.fast())
            .focus_ring(2.0, 1.0, accent)
    } else {
        b.disabled(true)
    }
}

/// A button with its press handler (only when enabled).
pub(crate) fn action(
    t: &Tokens,
    accent: Color,
    z: f32,
    key: &'static str,
    caption: &str,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let b = button(t, accent, z, key, caption, enabled);
    if enabled { b.on_press(on_press) } else { b }
}

/// A long-running button with its press handler (only when idle).
#[allow(clippy::too_many_arguments)]
fn long_action(
    t: &Tokens,
    accent: Color,
    z: f32,
    key: &'static str,
    caption: &str,
    loading: &str,
    busy: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let b = busy_button(t, accent, z, key, caption, loading, busy);
    if busy { b } else { b.on_press(on_press) }
}

// ---- data grid ----------------------------------------------------------------------------

/// Sorted row indices for `column` (ties by id). Pure, so it runs on a task thread.
pub fn sort_order(rows: &[Row], column: &str, dir: SortDir) -> Vec<u32> {
    let mut order: Vec<u32> = (0..rows.len() as u32).collect();
    let key = |a: &Row, b: &Row| match column {
        "name" => a.name.cmp(&b.name),
        "category" => a.category.cmp(&b.category),
        "price" => a.price.total_cmp(&b.price),
        "created" => a.created_at.cmp(&b.created_at),
        _ => a.id.cmp(&b.id),
    };
    order.sort_by(|&i, &j| {
        let (a, b) = (&rows[i as usize], &rows[j as usize]);
        dir.apply(key(a, b)).then(a.id.cmp(&b.id))
    });
    order
}

/// The data grid: Rune-kit's `Table` (sticky header, sort, resizable columns, virtualized rows,
/// keyboard navigation, selection) over the loaded rows; 80 / 220 / 140 / 110 / flexible columns, then Trend (120).
/// The narrowest the grid lays out: 80 + 220 + 140 + 110 and the date column's minimum.
const GRID_MIN_CREATED: f32 = 150.0;
const GRID_TREND: f32 = 120.0;
// The date needs 150 pt with the cell padding, and 1024 pt minus the sidebar leaves 823 pt.
const GRID_NAME: f32 = 220.0;
const GRID_MIN_WIDTH: f32 = 80.0 + GRID_NAME + 140.0 + 110.0 + GRID_TREND + GRID_MIN_CREATED;

/// The part of the grid that scrolls: the kit's inner viewport. The key of the table itself
/// (`list`) scrolls nothing.
pub const GRID_VIEWPORT: &str = "list/viewport-scroll-area/viewport";

fn grid(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let body = TextStyle::new(t.font_md * z, 400.0);
    let style = TableStyle {
        row_height: t.row_height * z,
        header_height: 28.0 * z,
        cell_pad: t.space_md,
        font: body,
        mono: body.family(Family::Mono).features("'tnum' 1"),
        header_font: TextStyle::new(t.font_sm * z, 500.0),
        text: t.text,
        muted: t.text_muted,
        header_text: t.text_muted,
        rule: t.border,
        selected: t.selection,
        stripe: t.surface,
    };
    let kit = theme::kit(t, accent);
    let spark = crate::charts::series_colors(t, accent);
    // The cell content: the 120 px column minus the cell padding, one row high.
    let spark_size = [GRID_TREND - 2.0 * t.space_md, t.row_height * z];
    Table::new(
        |s: &State| &s.table,
        |s: &mut State| &mut s.table,
        |s: &State| s.visible_len(),
        |s: &State, i| Cow::Owned(s.row(i).id.to_string()),
    )
    .column(
        TableColumn::new("id", "ID")
            .width(80.0)
            .min(48.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("name", "Name")
            .width(GRID_NAME)
            .min(80.0)
            .sortable(),
    )
    .column(
        TableColumn::new("category", "Category")
            .width(140.0)
            .min(80.0)
            .sortable(),
    )
    .column(
        TableColumn::new("price", "Price")
            .width(110.0)
            .min(64.0)
            .align(Align::End)
            .sortable(),
    )
    .column(
        TableColumn::new("created", "Created")
            .flex(1.0)
            .min(GRID_MIN_CREATED)
            .sortable(),
    )
    .column(
        TableColumn::new("trend", "Trend")
            .width(GRID_TREND)
            .min(GRID_TREND),
    )
    .cell(move |s: &State, i, column| {
        let r = s.row(i);
        match column {
            "id" => GridCell::text(r.id.to_string()).mono(),
            "name" => GridCell::text(&r.name),
            "category" => GridCell::text(&r.category),
            "price" => GridCell::text(r.price_text()),
            "trend" => GridCell::el(crate::charts::sparkline(s, spark, r.id, spark_size)),
            _ => GridCell::text(r.created_text()),
        }
    })
    .row(|s: &State, i, row| {
        let id = s.row(i).id;
        // Double click opens the item page (Return still opens the child window).
        row.on_double_press(move |s: &mut State, tx: &mut Tx| s.navigate(Route::Item(id), tx))
            // Dragging the row out of the window carries it as a `.json` file.
            .drag_out(move |s: &State| s.row_drag_item(id))
            .on_secondary_press(move |s: &mut State, press, tx| {
                if !s.table.is_selected(&id.to_string()) {
                    s.table.select(id.to_string());
                }
                s.row_context_menu(tx, id, press);
            })
    })
    .on_sort(|s: &mut State, column, dir, _| s.start_sort(column, dir))
    .on_open(|s: &mut State, id, tx| s.open_row(id, tx))
    // Wider than the page (the minimum of every column): scroll sideways, with bars on both axes.
    // Otherwise the flexible column fills the width and only the vertical bar shows.
    .scroll_wide(grid_is_wide(s))
    .scroll_bar_styled(theme::scrollbar(t, &kit))
    .zebra(true)
    .style(style)
    .name("Items")
    .build(s, &kit)
    // A `.json` file dropped on the grid is imported.
    .on_drop_files(|s: &mut State, files, _| s.import_dropped(files))
    .accepts_extensions(&["json"])
    .key("list")
    // Rows that replace the empty state fade in on `normal_ms` (no layout jump).
    .transition(rune::Transition::opacity())
    .transition_motion(t.motion.normal(), t.motion.fast())
    .grow(1.0)
    .min_h(0.0)
}

// ---- main window --------------------------------------------------------------------------

/// The search field: Obel Mono, `Search items`, 240 to 420 px.
fn search_box(s: &State, t: &Tokens, accent: Color) -> El {
    crate::bench_editor::view_query_len(s.query.text.len());
    text_input(
        &s.query,
        TextStyle::new(t.font_md, 400.0).family(Family::Mono),
    )
    .key("search")
    .single_line()
    .on_edit(|s: &mut State| &mut s.query)
    .on_input_change(|s: &mut State, _| search_changed(s))
    .label("Search items")
    .placeholder("Search items", t.text_muted)
    .grow(1.0)
    .min_w(240.0)
    .max_w(420.0)
    .h(28.0)
    .px(t.space_sm)
    .py(5.0)
    .radius(t.radius_md)
    .fill(t.surface)
    .border(1.0, t.border)
    .focus_ring(2.0, 1.0, accent)
}

fn framework_label() -> String {
    let rev = env!("BENCH_RUNE_REV");
    format!("Rune {}", &rev[..7.min(rev.len())])
}

fn toolbar(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let group = || row().items_center().gap(t.space_sm);
    let db = group()
        .child(long_action(
            t,
            accent,
            z,
            "db-load",
            "Load from Database",
            "Loading…",
            s.loading,
            |s, _| s.start_load(),
        ))
        .child(long_action(
            t,
            accent,
            z,
            "db-insert",
            "Insert 10,000 Rows",
            "Inserting…",
            s.writing,
            |s, _| s.start_insert(),
        ));
    let net = group()
        .child(long_action(
            t,
            accent,
            z,
            "http-fetch",
            "Fetch from Server",
            "Fetching…",
            s.fetching,
            |s, _| s.start_fetch(None),
        ))
        .child(long_action(
            t,
            accent,
            z,
            "http-fetch-100",
            "Fetch 100 Requests",
            "Fetching…",
            s.fetching,
            |s, _| s.start_fetch_many(),
        ));
    let mut windows = group()
        .child(action(
            t,
            accent,
            z,
            "open-child",
            "Open Window",
            s.children.len() < MAX_CHILDREN,
            |s, tx| {
                s.open_child(tx);
            },
        ))
        .child(action(
            t,
            accent,
            z,
            "check-update",
            "Check for Updates…",
            true,
            |s, _| s.start_update_check(),
        ));
    if s.update.is_some() {
        windows = windows.child(action(
            t,
            accent,
            z,
            "install-update",
            "Install and Relaunch",
            true,
            |s, _| s.start_install(),
        ));
    }
    row()
        .key("toolbar")
        .w_full()
        .min_h(44.0 * z)
        .items_center()
        .flex_wrap()
        .gap(t.space_lg)
        .px(t.space_lg)
        .py(t.space_xs)
        .child(db)
        .child(net)
        .child(windows)
}

/// A banner slides down 8 px and fades in; dismissing it slides up and fades out.
fn banner_motion() -> rune::Transition {
    rune::Transition::offset(0.0, -8.0).combined(rune::Transition::opacity())
}

/// The banner for a background panic: what failed and a Dismiss button.
fn crash_banner(t: &Tokens, accent: Color, z: f32, report: &crate::crash::Report) -> El {
    let message = report.banner();
    row()
        .key("crash-banner")
        .transition(banner_motion())
        .transition_motion(t.motion.normal(), t.motion.normal())
        .role("alert")
        .label(message.clone())
        .w_full()
        .items_center()
        .gap(t.space_md)
        .px(t.space_lg)
        .py(t.space_sm)
        .fill(t.danger.alpha(0.12))
        .child(
            text(message)
                .font(font(t, z, t.font_md, 500.0))
                .color(t.danger)
                .truncate()
                .shrink(),
        )
        .child(el().grow(1.0))
        .child(action(
            t,
            accent,
            z,
            "crash-dismiss",
            "Dismiss",
            true,
            |s, _| {
                s.crash = None;
            },
        ))
}

/// A banner above the grid: what failed and the one thing to try.
fn banner(s: &State, t: &Tokens, accent: Color, z: f32, kind: ErrorKind) -> El {
    let (message, key, caption) = match kind {
        ErrorKind::Server => ("Could not reach the server.", "banner-retry", "Try Again"),
        ErrorKind::Database => (
            "Could not open the database.",
            "banner-choose",
            "Choose Database…",
        ),
    };
    let act = action(t, accent, z, key, caption, true, move |s, tx| match kind {
        ErrorKind::Server => {
            s.error = None;
            s.start_fetch(None);
        }
        ErrorKind::Database => s.choose_database(tx),
    });
    let _ = s;
    row()
        .key("banner")
        .transition(banner_motion())
        .transition_motion(t.motion.normal(), t.motion.normal())
        .role("alert")
        .label(message)
        .w_full()
        .items_center()
        .gap(t.space_md)
        .px(t.space_lg)
        .py(t.space_sm)
        .fill(t.danger.alpha(0.12))
        .child(
            text(message)
                .font(font(t, z, t.font_md, 500.0))
                .color(t.danger),
        )
        .child(el().grow(1.0))
        .child(act)
}

/// Nothing loaded yet: the title, one sentence, and the two ways to load.
fn empty_state(t: &Tokens, accent: Color, z: f32) -> El {
    col()
        .key("empty")
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(t.space_sm)
        .child(title(t, z, "No data loaded"))
        .child(
            text("Load items from the database or fetch them from the server.")
                .font(font(t, z, t.font_md, 400.0))
                .color(t.text_muted),
        )
        .child(
            row()
                .gap(t.space_sm)
                .child(action(
                    t,
                    accent,
                    z,
                    "empty-load",
                    "Load from Database",
                    true,
                    |s, _| s.start_load(),
                ))
                .child(action(
                    t,
                    accent,
                    z,
                    "empty-fetch",
                    "Fetch from Server",
                    true,
                    |s, _| s.start_fetch(None),
                )),
        )
}

fn no_match(s: &State, t: &Tokens, z: f32) -> El {
    col().key("no-match").grow(1.0).min_h(0.0).center().child(
        text(format!("No items match “{}”.", s.query.text))
            .font(font(t, z, t.font_md, 400.0))
            .color(t.text_muted),
    )
}

fn status_bar(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let busy = s.loading || s.writing || s.fetching;
    let mut bar = row()
        .key("status")
        .w_full()
        .h(28.0 * z)
        .items_center()
        .gap(t.space_md)
        .px(t.space_lg)
        .child(muted(t, z, s.status.clone()));
    if !s.notice.is_empty() {
        bar = bar.child(muted(t, z, format!("· {}", s.notice)));
    }
    bar = bar.child(el().grow(1.0));
    if busy {
        let track = 120.0;
        bar = bar.child(
            el().key("progress")
                .role("progressbar")
                .label("Progress")
                .w(track)
                .h(6.0)
                .radius(3.0)
                .fill(t.border)
                .child(
                    el().w(track * s.progress.clamp(0.0, 1.0))
                        .h(6.0)
                        .radius(3.0)
                        .fill(accent)
                        // A new value eases on `normal_ms`.
                        .frame_motion(t.motion.normal()),
                ),
        );
    }
    if s.bench.is_some() {
        // Scenarios keep the window drawing with a change per frame (Rune draws only on change);
        // a one pixel dot whose alpha flips is invisible but is a real change.
        let a = if s.beat.is_multiple_of(2) { 0.0 } else { 0.02 };
        bar = bar.child(el().w(1.0).h(1.0).fill(t.text.alpha(a)));
    }
    col()
        .w_full()
        .child(el().w_full().h(1.0).fill(t.border))
        .child(bar)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // Follows the system appearance (the view re-runs when it flips) unless the View menu forced
    // light or dark.
    s.seen_dark.set(cx.system_dark());
    let z = s.zoom;
    let theme = theme_for(s, cx);
    let t = &*theme;
    let accent = t.accent_or(cx.accent());
    s.win_size.set(cx.window_size());
    s.reduced_motion.set(cx.is_reduced_motion());
    if let Some(stress) = &s.stress {
        return crate::layout::stress_view(s, stress, t, cx.window_size());
    }
    let insets = cx.chrome_insets();
    let custom_bar = insets.height > 0.0;

    // Titlebar, 40 px, drags the window (a double press zooms): the product name, the search
    // field centered, the framework label on the right, clear of the traffic lights.
    let bar = row()
        .key("titlebar")
        .window_drag()
        .w_full()
        .h(TITLEBAR_H)
        .items_center()
        .gap(t.space_md)
        .pl(insets.leading.max(12.0) + 4.0)
        .pr(insets.trailing.max(t.space_lg))
        .child(crate::sidebar::toggle_button(s, t, accent))
        .child(
            text("Battle Rune")
                .font(font(t, z, t.font_md, 600.0))
                .color(t.text),
        )
        .child(el().grow(1.0))
        .child(search_box(s, t, accent))
        .child(el().grow(1.0))
        .child(muted(t, z, framework_label()));

    let mut root = col().w_full().h_full().min_h(0.0).fill(t.background);
    if custom_bar {
        root = root.child(bar);
    } else {
        root = root.child(
            row()
                .w_full()
                .items_center()
                .gap(t.space_md)
                .px(t.space_lg)
                .py(t.space_sm)
                .child(crate::sidebar::toggle_button(s, t, accent))
                .child(el().grow(1.0))
                .child(search_box(s, t, accent))
                .child(el().grow(1.0))
                .child(muted(t, z, framework_label())),
        );
    }
    // A panic on a background thread: the app keeps running and says so on every route.
    if let Some(report) = &s.crash {
        root = root.child(crash_banner(t, accent, z, report));
    }
    let body = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(sidebar(s, t, accent))
        .child(crate::sidebar::divider(s, t))
        .child(page(s, t, accent, z, cx.window_size().1));
    root.child(body)
        // A trackpad swipe arrives as horizontal scroll, a mouse back/forward button as a button.
        .on_wheel(swipe_nav)
        .on_button(|s: &mut State, button, tx| match button {
            rune::PointerButton::Back => s.nav_back(tx),
            rune::PointerButton::Forward => s.nav_forward(tx),
            _ => false,
        })
        // A CSV or Markdown file dropped on the window opens on the Files page.
        .on_drop_files(|s: &mut State, files, tx| {
            s.open_dropped(files, tx);
        })
        .accepts_extensions(&["csv", "md", "markdown"])
}

/// A sideways trackpad scroll goes back (fingers to the right) or forward, one step per swipe.
/// The handler takes the gesture from its first sideways delta: Rune gives a gesture that no
/// handler took at once to the scroll views, and the handler hears nothing more of it.
fn swipe_nav(s: &mut State, e: rune::WheelEvent, tx: &mut Tx) -> bool {
    // Pages that scroll sideways keep the gesture.
    let sideways = match s.route() {
        Route::Files => true,
        Route::Home => grid_is_wide(s),
        _ => false,
    };
    if !e.precise || e.mods.shift || sideways {
        return false;
    }
    match s.swipe.add(e.dx, e.dy, Instant::now()) {
        Some(Step::Back) => s.nav_back(tx),
        Some(Step::Forward) => s.nav_forward(tx),
        None => false,
    };
    e.dx.abs() > e.dy.abs()
}

/// The columns need more room than the window gives, so the grid scrolls sideways.
fn grid_is_wide(s: &State) -> bool {
    s.win_size.get().0 - s.sidebar.shown() - 1.0 < GRID_MIN_WIDTH
}

/// The sidebar: Rune-kit's `Sidebar` with one row per route, in the collapsible pane.
fn sidebar(s: &State, t: &Tokens, accent: Color) -> El {
    let kit = theme::kit(t, accent);
    // Rune-kit's `Sidebar::build` has its own scroll viewport and no way to give it a scroll bar,
    // so the list is built the way it builds it (a focus group whose selection follows focus) in
    // a viewport of the app's, with the app's bar.
    // The selection highlight is one element that slides to the new row on `normal_ms`
    // (`El::matched`: the old one leaves and the new one flies from its place); the rows draw no
    // selected fill of their own.
    let mut plain = kit.clone();
    plain.c.pressed = Color::TRANSPARENT;
    let rows = Route::SIDEBAR.map(|route| {
        let selected = s.route().section() == route;
        let mut cell = col().w_full();
        if selected {
            cell = cell.child(
                el().key("sidebar-highlight")
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(t.radius_md)
                    .fill(t.selection)
                    .matched("sidebar-highlight")
                    .matched_motion(t.motion.normal()),
            );
        }
        cell.child(
            SidebarRow::new(route.title())
                .selected(selected)
                .on_select(move |s: &mut State, tx: &mut Tx| s.navigate(route, tx))
                .build(&plain)
                .key(format!("route{}", route.path())),
        )
    });
    let list = col()
        .key("sidebar-list")
        .role("list")
        .label("Sections")
        .focus_group()
        .focus_follows()
        .w_full()
        .px(8.0)
        .pb(8.0)
        .children(rows);
    let scroller = col()
        .key("sidebar-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(list)
        .scroll_bar_styled(theme::scrollbar(t, &kit));
    crate::sidebar::pane(
        s,
        t,
        col()
            .key("sidebar")
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(scroller),
    )
}

/// The content of the current route.
fn page(s: &State, t: &Tokens, accent: Color, z: f32, win_h: f32) -> El {
    if s.images.scene {
        return crate::images::content(s, t, accent, z);
    }
    if s.web.scene {
        return crate::web_ui::scene_content(s, t, accent);
    }
    if s.terminal.scene {
        let width = s.win_size.get().0 - s.sidebar.shown() - 1.0;
        return crate::terminal_ui::content(s, t, width, win_h - TITLEBAR_H);
    }
    if s.charts.scene.is_some() {
        let width = s.win_size.get().0 - s.sidebar.shown() - 1.0;
        return crate::charts::scene_content(s, t, accent, z, width - 2.0 * t.space_lg);
    }
    match s.route() {
        Route::Home => home_page(s, t, accent, z),
        Route::Data => data_page(s, t, accent, z),
        Route::Files => crate::files::page(s, t, accent, z),
        Route::Editor => crate::editor::content(
            s,
            t,
            accent,
            z,
            win_h - TITLEBAR_H - 44.0 - 2.0 * t.space_lg,
        ),
        Route::Settings => settings_page(s, t, accent, z),
        Route::About => crate::about::view_embedded(s, t, accent, z),
        Route::Item(id) => item_page(s, t, accent, z, id),
    }
}

/// Home: the toolbar, the grid and the status bar.
fn home_page(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let mut root = col().grow(1.0).min_w(0.0).min_h(0.0);
    root = root.child(toolbar(s, t, accent, z));
    if let Some(kind) = s.error {
        root = root.child(banner(s, t, accent, z, kind));
    }
    let content = if s.source.is_empty() && !s.loading && !s.fetching {
        empty_state(t, accent, z)
    } else if s.visible_len() == 0 && !s.applied_query.is_empty() {
        no_match(s, t, z)
    } else {
        grid(s, t, accent, z)
    };
    root.child(content).child(status_bar(s, t, accent, z))
}

pub(crate) fn page_frame(t: &Tokens, z: f32, name: &str) -> El {
    col()
        .key(format!("page-{}", name.to_lowercase()))
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .padding(t.space_lg)
        .gap(t.space_md)
        .child(title(t, z, name))
}

/// Data: SQLite and HTTP actions with their last results.
fn data_page(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let group = |name: &str| {
        col()
            .gap(t.space_sm)
            .child(label(t, z, name.to_string()).role("heading"))
    };
    let sqlite = group("SQLite")
        .child(muted(
            t,
            z,
            format!("{} rows loaded", fmt_count(s.source.len())),
        ))
        .child(
            row()
                .gap(t.space_sm)
                .child(long_action(
                    t,
                    accent,
                    z,
                    "data-load",
                    "Load from Database",
                    "Loading…",
                    s.loading,
                    |s, _| s.start_load(),
                ))
                .child(long_action(
                    t,
                    accent,
                    z,
                    "data-insert",
                    "Insert 10,000 Rows",
                    "Inserting…",
                    s.writing,
                    |s, _| s.start_insert(),
                )),
        );
    let http = group("HTTP")
        .child(muted(
            t,
            z,
            if s.fetching {
                format!("Fetching… {}/{}", s.http_done, crate::http::MANY)
            } else {
                "Fetch items.json or 100 small requests.".to_string()
            },
        ))
        .child(
            row()
                .gap(t.space_sm)
                .child(long_action(
                    t,
                    accent,
                    z,
                    "data-fetch",
                    "Fetch from Server",
                    "Fetching…",
                    s.fetching,
                    |s, _| s.start_fetch(None),
                ))
                .child(long_action(
                    t,
                    accent,
                    z,
                    "data-fetch-100",
                    "Fetch 100 Requests",
                    "Fetching…",
                    s.fetching,
                    |s, _| s.start_fetch_many(),
                )),
        );
    page_frame(t, z, "Data")
        .child(sqlite)
        .child(http)
        .child(el().grow(1.0))
        .child(status_bar(s, t, accent, z))
}

/// Settings: a draft text size that only "Apply" commits. The page is rebuilt on every visit.
fn settings_page(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let db = s
        .db_path()
        .map_or("None".into(), |p| p.display().to_string());
    page_frame(t, z, "Settings")
        .child(label(t, z, format!("Database: {db}")))
        .child(label(
            t,
            z,
            format!(
                "Text size: {:.0}% (applied {:.0}%)",
                s.settings_draft * 100.0,
                z * 100.0
            ),
        ))
        .child(
            row()
                .gap(t.space_sm)
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-smaller",
                    "Smaller",
                    true,
                    |s, _| s.settings_draft = (s.settings_draft / 1.1).max(0.6),
                ))
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-larger",
                    "Larger",
                    true,
                    |s, _| s.settings_draft = (s.settings_draft * 1.1).min(2.0),
                ))
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-apply",
                    "Apply",
                    (s.settings_draft - z).abs() > 1e-3,
                    |s, _| s.zoom = s.settings_draft,
                )),
        )
        .child(
            row()
                .gap(t.space_sm)
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-route-database",
                    "Choose Database…",
                    true,
                    |s, tx| s.choose_database(tx),
                ))
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-route-dark",
                    "Toggle Dark Mode",
                    true,
                    |s, tx| s.toggle_dark(tx),
                )),
        )
        .child(settings_system_rows(
            s,
            t,
            accent,
            z,
            "settings-route-folder",
            "settings-route-allow",
        ))
}

/// Settings rows shared by the page and the window: the export folder and the notification
/// permission, each with its button.
fn settings_system_rows(
    s: &State,
    t: &Tokens,
    accent: Color,
    z: f32,
    folder_key: &'static str,
    allow_key: &'static str,
) -> El {
    let folder = s
        .export_dir
        .as_ref()
        .map_or("None".into(), |p| p.display().to_string());
    let mut notifications = row().gap(t.space_sm).items_center().child(label(
        t,
        z,
        format!("Notifications: {}", s.notify_permission.text()),
    ));
    if s.notify_permission == crate::interop::Permission::NotAsked {
        notifications = notifications.child(action(
            t,
            accent,
            z,
            allow_key,
            "Allow Notifications",
            true,
            |s, _| s.ask_notification_permission(),
        ));
    }
    col()
        .gap(t.space_md)
        .child(label(t, z, format!("Export folder: {folder}")))
        .child(row().gap(t.space_sm).child(action(
            t,
            accent,
            z,
            folder_key,
            "Choose Folder…",
            true,
            |s, tx| s.choose_export_folder(tx),
        )))
        .child(notifications)
        .child(launch_at_login(s, t, accent, z))
        .child(keep_running(s, t, accent, z))
        .child(api_token(s, t, accent, z))
}

/// "Keep Running When Closed": a switch, same as the tray menu's checkbox.
fn keep_running(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let kit = theme::kit(t, accent);
    let switch = rune_kit::Switch::new(s.keep_running)
        .label("Keep Running When Closed")
        .hide_label()
        .on_toggle(|s: &mut State| s.set_keep_running(!s.keep_running));
    row()
        .key("keep-running")
        .gap(t.space_md)
        .items_center()
        .child(label(t, z, "Keep Running When Closed"))
        .child(switch.build(&kit))
}

/// "API token": a dummy token kept in the Keychain, read back, shown masked.
fn api_token(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    row()
        .key("api-token")
        .gap(t.space_sm)
        .items_center()
        .child(label(t, z, "API token"))
        .child(muted(t, z, s.secret.text()))
        .child(action(
            t,
            accent,
            z,
            "token-save",
            "Save Token",
            true,
            |s, _| s.save_secret(),
        ))
        .child(action(
            t,
            accent,
            z,
            "token-remove",
            "Remove Token",
            s.secret != crate::secure::Secret::Empty,
            |s, _| s.remove_secret(),
        ))
}

/// "Launch at Login": a switch, and what the system says about it.
fn launch_at_login(s: &State, t: &Tokens, accent: Color, z: f32) -> El {
    let kit = theme::kit(t, accent);
    let mut switch = rune_kit::Switch::new(s.login.is_on())
        .label("Launch at Login")
        .hide_label()
        .on_toggle(|s: &mut State| s.set_launch_at_login(!s.login.is_on()));
    if !s.login.can_toggle() {
        switch = switch.disabled(true);
    }
    row()
        .key("launch-at-login")
        .gap(t.space_md)
        .items_center()
        .child(label(t, z, "Launch at Login"))
        .child(switch.build(&kit))
        .child(muted(t, z, s.login.text()))
}

/// `/item/<id>`: Back and the title in one row, the fields, and Copy as JSON.
fn item_page(s: &State, t: &Tokens, accent: Color, z: f32, id: i64) -> El {
    let back = action(
        t,
        accent,
        z,
        "item-back",
        "Back",
        s.router.can_go_back(),
        |s, tx| {
            s.nav_back(tx);
        },
    );
    let name = format!("Item {id}");
    let mut page = col()
        .key(format!("page-item-{id}"))
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .padding(t.space_lg)
        .gap(t.space_md)
        .child(
            row()
                .gap(t.space_md)
                .items_center()
                .child(back)
                .child(title(t, z, &name)),
        );
    match &s.item {
        Some(r) => {
            for (name, value) in [
                ("ID", r.id.to_string()),
                ("Name", r.name.clone()),
                ("Category", r.category.clone()),
                ("Price", r.price_text()),
                ("Created", r.created_text()),
            ] {
                page = page.child(
                    row()
                        .gap(t.space_md)
                        .child(muted(t, z, name.to_string()).w(90.0 * z).shrink())
                        .child(label(t, z, value)),
                );
            }
            let copy = action(t, accent, z, "item-copy", "Copy as JSON", true, |s, tx| {
                if let Some(row) = &s.item {
                    tx.copy(row.json().to_string());
                }
            });
            page.child(row().child(copy))
        }
        None => page.child(muted(t, z, "Loading the item…")),
    }
}

// ---- child and utility windows ------------------------------------------------------------

/// A round caption button for the frameless child windows.
fn caption_button(t: &Tokens, accent: Color, key: &'static str, glyph: &str, name: &str) -> El {
    el().key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .size(22.0, 22.0)
        .radius(11.0)
        .hover_fill(t.surface_alt)
        .hover_motion(t.motion.fast(), t.motion.fast())
        .press_scale(t.motion.press_scale)
        .press_motion(t.motion.fast(), t.motion.fast())
        .focus_ring(2.0, 1.0, accent)
        .center()
        .child(
            text(glyph.to_string())
                .font(TextStyle::new(t.font_md, 600.0))
                .color(t.text),
        )
}

pub fn child_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    let accent = t.accent_or(cx.accent());
    let z = s.zoom;
    let n = cx
        .window_key()
        .and_then(|k| k.strip_prefix("child-"))
        .and_then(|k| k.parse::<usize>().ok())
        .unwrap_or(0)
        + 1;
    let key = format!("child-{}", n - 1);
    let open_ms = s
        .children
        .iter()
        .find(|c| c.key == key)
        .and_then(|c| c.open_ms);
    let bar = row()
        .key("child-bar")
        .window_drag()
        .w_full()
        .h(CHILD_BAR_H)
        .items_center()
        .gap(t.space_sm)
        .px(t.space_md)
        .child(label(t, z, format!("Window {n}")).font(TextStyle::new(t.font_md * z, 600.0)))
        .child(el().grow(1.0))
        .child(
            caption_button(t, accent, "child-minimize", "–", "Minimize")
                .on_press(|_: &mut State, tx: &mut Tx| tx.minimize()),
        )
        .child(
            caption_button(t, accent, "child-close", "×", "Close")
                .on_press(|_: &mut State, tx: &mut Tx| tx.close_window()),
        );
    let mut body = col()
        .grow(1.0)
        .padding(t.space_lg)
        .gap(t.space_sm)
        .child(title(t, z, format!("Window {n} of {MAX_CHILDREN}")))
        .child(muted(
            t,
            z,
            match open_ms {
                Some(ms) => format!("Opened in {}", fmt_duration(ms)),
                None => "Opening…".to_string(),
            },
        ));
    if let Some(row_) = &s.detail {
        body = body.child(muted(
            t,
            z,
            format!("Row {} · {} · {}", row_.id, row_.name, row_.price_text()),
        ));
    }
    body = body
        .child(el().grow(1.0))
        .child(row().child(el().grow(1.0)).child(action(
            t,
            accent,
            z,
            "child-close-button",
            "Close",
            true,
            |_, tx| tx.close_window(),
        )));
    // Translucent fill over the system material: vibrancy on macOS, blur where the platform
    // offers it, the plain fill elsewhere. Rounded corners are the element's own radius.
    // Opening fades the content in and scales it up from 96% on `normal_ms` (it starts at the
    // first presented frame); Reduce Motion turns the scale off and fades only.
    let opening = s
        .children
        .iter()
        .any(|c| c.key == key && c.open_ms.is_none());
    let shown = !opening;
    col()
        .w_full()
        .h_full()
        .radius(t.radius_lg)
        .fill(t.background.alpha(0.78))
        .system_material(SystemMaterial::Popover)
        .child(
            col()
                .key("child-content")
                .w_full()
                .h_full()
                .opacity(if shown { 1.0 } else { 0.0 })
                .opacity_motion(t.motion.normal())
                .scale(if shown { 1.0 } else { 0.96 })
                .scale_motion(t.motion.normal())
                .child(bar)
                .child(body),
        )
}

/// One line in six scripts (docs/test-app.md, phase 2 item 5): Latin, Japanese and Chinese, Arabic
/// (right to left, inside the line), Devanagari, Thai, and an emoji ZWJ sequence (a family).
/// The same string is in every bench app.
pub const MIXED_SCRIPTS: &str = "Hello \u{65e5}\u{672c}\u{8a9e} \u{4e2d}\u{6587} \
\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \
\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{e2a}\u{e27}\u{e31}\u{e2a}\u{e14}\u{e35} \
\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";

/// The sample of every font row, the same in every app.
const FONT_SAMPLE: &str = "Hamburgefonstiv 0123 äöü 漢字 🙂";

pub fn fonts_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    let z = s.zoom;
    let families: [(&str, Family); 4] = [
        ("Allo", Family::Named("Allo")),
        ("Obel Mono", Family::Named("Obel Mono")),
        ("Helvetica Neue", Family::Named("Helvetica Neue")),
        ("Menlo", Family::Named("Menlo")),
    ];
    let weights: [(&str, f32); 3] = [("Regular", 400.0), ("Medium", 500.0), ("Bold", 700.0)];
    let mut root = col()
        .w_full()
        .h_full()
        .fill(t.background)
        .padding(t.space_lg)
        .gap(t.space_xs)
        .child(muted(t, z, "Mixed scripts"))
        .child(
            text(MIXED_SCRIPTS)
                .key("font-mixed")
                .font(TextStyle::new(t.font_lg * z, 400.0))
                .color(t.text)
                .wrap(),
        );
    for (name, family) in families {
        for (weight_name, weight) in weights {
            root = root.child(
                row()
                    .gap(t.space_md)
                    .items_center()
                    .child(
                        muted(t, z, format!("{name} {weight_name}"))
                            .w(150.0 * z)
                            .shrink(),
                    )
                    .child(
                        text(FONT_SAMPLE)
                            .key(format!("font-{name}-{weight_name}"))
                            .font(TextStyle::new(t.font_md * z, weight).family(family))
                            .color(t.text),
                    ),
            );
        }
    }
    root
}

pub fn settings_view(s: &State, cx: &mut Cx<State>) -> El {
    let theme = theme_for(s, cx);
    let t = &*theme;
    let accent = t.accent_or(cx.accent());
    let z = s.zoom;
    let db = s
        .db_path()
        .map_or("None".into(), |p| p.display().to_string());
    col()
        .w_full()
        .h_full()
        .fill(t.background)
        .padding(t.space_lg)
        .gap(t.space_md)
        .child(title(t, z, "Settings"))
        .child(label(t, z, format!("Database: {db}")))
        .child(label(t, z, format!("Zoom: {:.0}%", z * 100.0)))
        .child(
            row()
                .gap(t.space_sm)
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-database",
                    "Choose Database…",
                    true,
                    |s, tx| s.choose_database(tx),
                ))
                .child(action(
                    t,
                    accent,
                    z,
                    "settings-dark",
                    "Toggle Dark Mode",
                    true,
                    |s, tx| s.toggle_dark(tx),
                )),
        )
        .child(settings_system_rows(
            s,
            t,
            accent,
            z,
            "settings-folder",
            "settings-allow",
        ))
}

/// Options of the "Choose Database…" dialog.
pub fn database_dialog() -> FileDialogOptions {
    let mut options =
        FileDialogOptions::new().filter("SQLite database", &["db", "sqlite", "sqlite3"]);
    options.title = "Choose Database".into();
    options
}
