//! The sidebar, the route pages and the navigation methods of the main window. The pages
//! that keep state (Home's list and scroll position, the search text in the titlebar) are
//! kept alive by `MainView`; Settings is rebuilt on every visit, About is built on the first
//! visit and kept (docs/research/gpui.md, "Screen and page routing").

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    AnyElement, AppContext as _, ClipboardItem, Context, Div, FontWeight, MouseButton,
    NavigationDirection, Render, SharedString, Window, div, prelude::*, px,
};

use crate::actions::{self, UiState};
use crate::db::{self, Row};
use crate::fonts::Fonts;
use crate::router::Route;
use crate::ui::{MainView, Theme, button, enabled_when, layout};

pub const SIDEBAR_WIDTH: f32 = 200.0;

/// How many `SettingsView`s were built. A test reads it to show the page is rebuilt on every
/// visit.
pub static SETTINGS_BUILT: AtomicUsize = AtomicUsize::new(0);

/// What the `/item/<id>` page shows.
pub struct ItemPage {
    pub id: i64,
    pub state: ItemState,
}

pub enum ItemState {
    Loading,
    Found(Row),
    Missing,
}

impl MainView {
    #[cfg(test)]
    pub fn route(&self) -> Route {
        self.router.current()
    }

    /// Shows `route` (the same code a sidebar click runs).
    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        if self.router.go(route) {
            self.enter_route(window, cx);
        }
    }

    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.router.back().is_some() {
            self.enter_route(window, cx);
        }
    }

    pub fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.router.forward().is_some() {
            self.enter_route(window, cx);
        }
    }

    /// Builds or drops the per-route state for the route that is now current.
    pub(crate) fn enter_route(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.router.current();
        // Settings is rebuilt each visit: leaving it drops the page and its unsaved changes.
        if route != Route::Settings {
            self.settings_page = None;
        }
        if !matches!(route, Route::Item(_)) {
            self.item = None;
            self.item_task = None;
        }
        match route {
            Route::Settings => {
                let page = cx.new(SettingsView::new);
                self.settings_page = Some(page);
            }
            Route::About if self.about_page.is_none() => {
                self.about_page = Some(cx.new(|cx| crate::about::AboutView::new(window, cx, true)));
            }
            Route::Editor if self.editor_panel.is_none() => {
                let tab = self.editor_tab;
                self.editor_panel = Some(cx.new(|cx| crate::editor::EditorPanel::new(tab, cx)));
            }
            Route::Item(id) => self.load_item(id, window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The row from the grid when it is loaded, otherwise one query on the background pool.
    fn load_item(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter().find(|row| row.id == id) {
            self.item = Some(ItemPage {
                id,
                state: ItemState::Found(row.clone()),
            });
            return;
        }
        self.item = Some(ItemPage {
            id,
            state: ItemState::Loading,
        });
        let path = self.endpoints.db.clone();
        self.item_task = Some(cx.spawn_in(window, async move |this, cx| {
            let row = cx
                .background_executor()
                .spawn(async move { path.and_then(|path| db::item_by_id(&path, id)) })
                .await;
            this.update(cx, |view, cx| {
                if let Some(page) = view.item.as_mut().filter(|page| page.id == id) {
                    page.state = row.map_or(ItemState::Missing, ItemState::Found);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(crate) fn render_sidebar(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let current = self.router.current().section();
        div()
            .id("sidebar")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .p(px(theme.spacing_sm))
            .gap(px(2.0))
            .bg(theme.surface)
            .border_r_1()
            .border_color(theme.border)
            .children(Route::SIDEBAR.into_iter().enumerate().map(|(ix, route)| {
                let selected = route == current;
                div()
                    .id(("nav", ix))
                    .tab_index(30 + ix as isize)
                    .border_2()
                    .border_color(theme.surface)
                    .focus(move |style| style.border_color(theme.accent))
                    .h(px(30.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(theme.spacing_sm))
                    .rounded(px(theme.radius_md))
                    .cursor_pointer()
                    .when(selected, |item| {
                        item.bg(theme.selection).font_weight(FontWeight::MEDIUM)
                    })
                    .when(!selected, |item| {
                        item.hover(move |style| style.bg(theme.surface_alt))
                    })
                    .child(route.title())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate(route, window, cx);
                    }))
            }))
            .into_any_element()
    }

    pub(crate) fn render_route(
        &mut self,
        theme: Theme,
        query: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let zoom = cx.global::<UiState>().zoom();
        match self.router.current() {
            Route::Home => self.render_home(theme, query, cx),
            Route::Data => self.render_data_page(theme, zoom, cx),
            Route::Files => self.render_files_page(theme),
            Route::Editor => match self.editor_panel.clone() {
                Some(panel) => panel.into_any_element(),
                None => div().into_any_element(),
            },
            Route::Settings => match self.settings_page.clone() {
                Some(page) => page.into_any_element(),
                None => div().into_any_element(),
            },
            Route::About => match self.about_page.clone() {
                Some(page) => page.into_any_element(),
                None => div().into_any_element(),
            },
            Route::Item(_) => self.render_item_page(theme, cx),
        }
    }

    /// Data: the SQLite and HTTP actions with the same status bar as Home.
    fn render_data_page(&mut self, theme: Theme, zoom: f32, cx: &mut Context<Self>) -> AnyElement {
        let idle = !self.busy && !cx.global::<UiState>().writing;
        let section = |title: &'static str, text: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(theme.spacing_sm))
                .child(
                    div()
                        .text_size(px(theme.font_lg))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(div().text_color(theme.text_muted).child(text))
        };
        let row = || div().flex().gap(px(layout::GAP)).mt(px(theme.spacing_sm));
        let page = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p(px(theme.spacing_lg))
            .gap(px(theme.spacing_lg * 1.5))
            .child(
                section(
                    "SQLite",
                    "Read and write the items table on a background thread.",
                )
                .child(
                    row()
                        .child(
                            enabled_when(
                                button(
                                    "data-load",
                                    "Load from Database",
                                    layout::LOAD_WIDTH,
                                    1,
                                    theme,
                                ),
                                idle,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if !this.busy {
                                        this.start_load(window, cx)
                                    }
                                },
                            )),
                        )
                        .child(
                            enabled_when(
                                button(
                                    "data-insert",
                                    "Insert 10,000 Rows",
                                    layout::INSERT_WIDTH,
                                    2,
                                    theme,
                                ),
                                idle,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if !this.busy && !cx.global::<UiState>().writing {
                                        this.start_insert(window, cx)
                                    }
                                },
                            )),
                        ),
                ),
            )
            .child(
                section(
                    "HTTP",
                    "Fetch items from the server at the base URL given with --http-base.",
                )
                .child(
                    row()
                        .child(
                            enabled_when(
                                button(
                                    "data-fetch",
                                    "Fetch from Server",
                                    layout::FETCH_WIDTH,
                                    3,
                                    theme,
                                ),
                                idle,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if !this.busy {
                                        this.start_http_fetch(None, window, cx)
                                    }
                                },
                            )),
                        )
                        .child(
                            enabled_when(
                                button(
                                    "data-fetch-many",
                                    "Fetch 100 Requests",
                                    layout::FETCH_MANY_WIDTH,
                                    4,
                                    theme,
                                ),
                                idle,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if !this.busy {
                                        this.start_http_many(window, cx)
                                    }
                                },
                            )),
                        ),
                ),
            );
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(page)
            .child(self.render_status_bar(theme, zoom))
            .into_any_element()
    }

    /// Files: the Files window and its content are phase 2 item 16 (another batch).
    fn render_files_page(&self, theme: Theme) -> AnyElement {
        empty_page(
            theme,
            "No file open",
            "Open a CSV or Markdown file to view it here.",
            Some(enabled_when(
                button("files-open", "Open File\u{2026}", 130.0, 1, theme),
                false,
            )),
        )
    }

    fn render_item_page(&mut self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let fonts = cx.global::<Fonts>().clone();
        let Some(page) = self.item.as_ref() else {
            return div().into_any_element();
        };
        let id = page.id;
        let back = self.router.can_go_back();
        let field = |label: &'static str, value: SharedString, mono: bool| {
            div()
                .flex()
                .items_baseline()
                .gap(px(theme.spacing_md))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_none()
                        .text_size(px(theme.font_sm))
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .when(mono, |value| value.font_family(fonts.mono.clone()))
                        .child(value),
                )
        };
        let header = div()
            .flex()
            .items_center()
            .gap(px(theme.spacing_md))
            .child(
                enabled_when(button("item-back", "Back", 72.0, 1, theme), back)
                    .on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx))),
            )
            .child(
                div()
                    .text_size(px(theme.font_lg))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Item {id}")),
            );
        let body: AnyElement = match &page.state {
            ItemState::Loading => div()
                .text_color(theme.text_muted)
                .child("Loading item\u{2026}")
                .into_any_element(),
            ItemState::Missing => div()
                .text_color(theme.danger)
                .child(format!("Item {id} was not found."))
                .into_any_element(),
            ItemState::Found(row) => {
                let json = row.json();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_sm))
                    .child(field("ID", row.id.to_string().into(), true))
                    .child(field("Name", row.name.clone(), false))
                    .child(field("Category", row.category.clone(), false))
                    .child(field("Price", row.price_text().into(), false))
                    .child(field(
                        "Created",
                        crate::format::created(&row.created_at).into(),
                        false,
                    ))
                    .child(div().mt(px(theme.spacing_md)).child(
                        button("item-copy", "Copy as JSON", 130.0, 2, theme).on_click(
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(json.clone()))
                            },
                        ),
                    ))
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .p(px(theme.spacing_lg))
            .gap(px(theme.spacing_lg))
            .child(header)
            .child(body)
            .into_any_element()
    }
}

/// A centered title, a line of text and an optional button (docs/design.md "Empty state").
fn empty_page(
    theme: Theme,
    title: &'static str,
    text: &'static str,
    action: Option<impl IntoElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing_sm))
        .child(
            div()
                .text_size(px(theme.font_lg))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(div().text_color(theme.text_muted).child(text))
        .children(action.map(|action| div().mt(px(theme.spacing_md)).child(action)))
        .into_any_element()
}

/// Mouse navigation buttons and trackpad swipes: GPUI 0.2.2 turns a two-finger swipe (and the
/// back/forward buttons of a mouse) into `MouseButton::Navigate` presses.
pub fn on_navigation_buttons(
    root: gpui::Stateful<Div>,
    cx: &mut Context<MainView>,
) -> gpui::Stateful<Div> {
    root.on_mouse_down(
        MouseButton::Navigate(NavigationDirection::Back),
        cx.listener(|this, _, window, cx| this.go_back(window, cx)),
    )
    .on_mouse_down(
        MouseButton::Navigate(NavigationDirection::Forward),
        cx.listener(|this, _, window, cx| this.go_forward(window, cx)),
    )
}

/// Settings. Built again on every visit, so a change that was not applied is gone when you
/// leave and come back.
pub struct SettingsView {
    /// Text size steps picked but not yet applied.
    pending_zoom: i32,
}

impl SettingsView {
    /// The native folder picker; the choice becomes the Export dialog's starting folder.
    fn choose_export_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(folder) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |_, cx| {
                cx.update_global::<UiState, _>(|state, _| state.export_dir = Some(folder));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn new(cx: &mut Context<Self>) -> Self {
        SETTINGS_BUILT.fetch_add(1, Ordering::Relaxed);
        Self {
            pending_zoom: cx.global::<UiState>().zoom_steps,
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let applied = cx.global::<UiState>().zoom_steps;
        let percent = (1.1f32.powi(self.pending_zoom.clamp(-4, 8)) * 100.0).round() as i32;
        let changed = self.pending_zoom != applied;
        let export_dir = cx.global::<UiState>().export_dir.clone();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .p(px(theme.spacing_lg))
            .gap(px(theme.spacing_lg))
            .child(
                div()
                    .text_size(px(theme.font_lg))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_sm))
                    .child(div().font_weight(FontWeight::MEDIUM).child("Text Size"))
                    .child(
                        div().text_color(theme.text_muted).child(
                            "Scales the text of every window. Choose a size, then apply it.",
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(layout::GAP))
                            .mt(px(theme.spacing_sm))
                            .child(button("zoom-out", "Smaller", 88.0, 1, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.pending_zoom = (this.pending_zoom - 1).max(-4);
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(56.0))
                                    .flex()
                                    .justify_center()
                                    .child(format!("{percent}%")),
                            )
                            .child(button("zoom-in", "Larger", 88.0, 2, theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.pending_zoom = (this.pending_zoom + 1).min(8);
                                    cx.notify();
                                }),
                            ))
                            .child(
                                enabled_when(
                                    button("zoom-apply", "Apply", 88.0, 3, theme),
                                    changed,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        let steps = this.pending_zoom;
                                        actions::set_zoom(cx, steps);
                                    },
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_sm))
                    .child(div().font_weight(FontWeight::MEDIUM).child("Export Folder"))
                    .child(div().text_color(theme.text_muted).child(
                        "Where the Export dialog starts. Without a folder it starts in Documents.",
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(layout::GAP))
                            .mt(px(theme.spacing_sm))
                            .child(
                                button("export-folder", "Choose Folder\u{2026}", 148.0, 4, theme)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.choose_export_folder(window, cx)
                                    })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(theme.text_muted)
                                    .child(export_dir.map_or_else(
                                        || SharedString::from("No folder chosen"),
                                        |dir| dir.display().to_string().into(),
                                    )),
                            ),
                    ),
            )
    }
}
