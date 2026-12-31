//! The sidebar, the route pages and the navigation methods of the main window. The pages
//! that keep state (Home's list and scroll position, the search text in the titlebar) are
//! kept alive by `MainView`; Settings is rebuilt on every visit, About is built on the first
//! visit and kept (docs/research/gpui.md, "Screen and page routing").

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    AnyElement, AppContext as _, ClipboardItem, Context, Div, FontWeight, MouseButton,
    NavigationDirection, Render, ScrollDelta, ScrollEvent, SharedString, Window, accesskit::Role,
    div, prelude::*, px,
};

use crate::actions::{self, UiState};
use crate::db::{self, Row};
use crate::fonts::Fonts;
use crate::router::Route;
use crate::swipe::Step;
use crate::ui::{MainView, Theme, button, enabled_when, layout};

pub const SIDEBAR_WIDTH: f32 = 200.0;

/// The dummy API token of Settings > API Token.
const DUMMY_TOKEN: &str = "battle-gpui-fast-dummy-token-0123456789";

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
            Route::Files if self.files_page.is_none() => {
                self.files_page = Some(cx.new(|_| crate::files::FilesView::new()));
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
            Route::Files => match self.files_page.clone() {
                Some(page) => page.into_any_element(),
                None => div().into_any_element(),
            },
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

    /// A `battle-gpui-fast://` link (or a message from a second instance): `row/<id>` opens that row's
    /// page, `route/<path>` any route.
    pub fn open_deep_link(
        &mut self,
        link: crate::integration::DeepLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::integration::DeepLink;
        let route = match link {
            DeepLink::Row(id) => Some(Route::Item(id)),
            DeepLink::Route(path) => Route::parse(&path),
        };
        match route {
            Some(route) => self.navigate(route, window, cx),
            None => {
                self.status = "That link does not name a page in this app.".into();
                cx.notify();
            }
        }
    }

    /// Shows the Files page and opens `path` in it: a file dropped on the window, a Home list
    /// drop that is not JSON, or File > Open File.
    pub fn open_in_files(
        &mut self,
        path: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(files) = self.show_files(window, cx) {
            files.update(cx, |files, cx| files.open(path, window, cx));
        }
    }

    /// File > Open File...: the open panel; the chosen file opens on the Files page.
    pub fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_task.is_some() {
            return;
        }
        let chosen = cx.prompt_for_paths(crate::files::open_panel());
        self.dialog_task = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = chosen.await;
            this.update_in(cx, |view, window, cx| {
                view.dialog_task = None;
                if let Ok(Ok(Some(paths))) = picked
                    && let Some(path) = paths.into_iter().next()
                {
                    view.open_in_files(path, window, cx);
                }
            })
            .ok();
        }));
    }

    fn show_files(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Entity<crate::files::FilesView>> {
        self.navigate(Route::Files, window, cx);
        self.files_page.clone()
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

/// Mouse navigation buttons and trackpad swipes. GPUI Fast turns the back and forward buttons of a
/// mouse into `MouseButton::Navigate` presses; a two-finger swipe arrives as scrolling.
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
    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
        let ScrollDelta::Pixels(delta) = event.delta else {
            return;
        };
        // Pages that scroll sideways keep the gesture.
        let sideways = match this.router.current() {
            Route::Files => true,
            Route::Home => this.grid_h_scroll.max_offset().x > px(0.0),
            _ => false,
        };
        if sideways || event.modifiers.shift {
            return;
        }
        let now = std::time::Instant::now();
        match this.swipe.add(delta.x.into(), delta.y.into(), now) {
            Some(Step::Back) => this.go_back(window, cx),
            Some(Step::Forward) => this.go_forward(window, cx),
            None => {}
        }
    }))
}

/// Settings. Built again on every visit, so a change that was not applied is gone when you
/// leave and come back.
pub struct SettingsView {
    /// Text size steps picked but not yet applied.
    pending_zoom: i32,
    /// What the Keychain row says: the result of the last Save, Read or Remove.
    token_status: SharedString,
    /// The login item (a LaunchAgent) exists.
    launch_at_login: bool,
    launch_status: Option<SharedString>,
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
            token_status: "Nothing read yet".into(),
            launch_at_login: crate::integration::home()
                .is_some_and(|home| crate::integration::launch_at_login(&home)),
            launch_status: None,
        }
    }

    /// Saves the dummy API token in the Keychain.
    fn save_token(&mut self, cx: &mut Context<Self>) {
        self.token_status = match crate::integration::keychain_set(DUMMY_TOKEN) {
            Ok(()) => "Saved to the Keychain".into(),
            Err(error) => format!("Could not save: {error}").into(),
        };
        cx.notify();
    }

    /// Reads it back (the token itself is not shown, only that it matches).
    fn read_token(&mut self, cx: &mut Context<Self>) {
        self.token_status = match crate::integration::keychain_get() {
            Ok(Some(token)) if token == DUMMY_TOKEN => {
                "Read back from the Keychain: it matches".into()
            }
            Ok(Some(_)) => "Read back a different value".into(),
            Ok(None) => "The Keychain has no token".into(),
            Err(error) => format!("Could not read: {error}").into(),
        };
        cx.notify();
    }

    fn remove_token(&mut self, cx: &mut Context<Self>) {
        self.token_status = match crate::integration::keychain_delete() {
            Ok(()) => "Removed from the Keychain".into(),
            Err(error) => format!("Could not remove: {error}").into(),
        };
        cx.notify();
    }

    /// Adds or removes the login item.
    fn toggle_launch_at_login(&mut self, cx: &mut Context<Self>) {
        let on = !self.launch_at_login;
        let result = crate::integration::home()
            .ok_or_else(|| "no home folder".to_string())
            .and_then(|home| {
                let exe = std::env::current_exe().map_err(|error| error.to_string())?;
                crate::integration::set_launch_at_login(&home, &exe, on)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(()) => {
                self.launch_at_login = on;
                self.launch_status = None;
            }
            Err(error) => self.launch_status = Some(format!("Could not change it: {error}").into()),
        }
        cx.notify();
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(cx);
        let applied = cx.global::<UiState>().zoom_steps;
        let percent = (1.1f32.powi(self.pending_zoom.clamp(-4, 8)) * 100.0).round() as i32;
        let changed = self.pending_zoom != applied;
        let export_dir = cx.global::<UiState>().export_dir.clone();
        let keep_running = cx.global::<UiState>().keep_running;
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_sm))
                    .child(div().font_weight(FontWeight::MEDIUM).child("API Token"))
                    .child(
                        div()
                            .text_color(theme.text_muted)
                            .child("Stores a dummy token in the macOS Keychain and reads it back."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(layout::GAP))
                            .mt(px(theme.spacing_sm))
                            .child(
                                button("token-save", "Save Token", 112.0, 5, theme)
                                    .on_click(cx.listener(|this, _, _, cx| this.save_token(cx))),
                            )
                            .child(
                                button("token-read", "Read Back", 104.0, 6, theme)
                                    .on_click(cx.listener(|this, _, _, cx| this.read_token(cx))),
                            )
                            .child(
                                button("token-remove", "Remove", 88.0, 7, theme)
                                    .on_click(cx.listener(|this, _, _, cx| this.remove_token(cx))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_color(theme.text_muted)
                                    .child(self.token_status.clone()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_sm))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Launch at Login"),
                    )
                    .child(div().text_color(theme.text_muted).child(
                        "Starts the app when you log in (a LaunchAgent in ~/Library/LaunchAgents).",
                    ))
                    .child(
                        div()
                            .id("launch-at-login")
                            .role(Role::CheckBox)
                            .aria_label("Launch at Login")
                            .tab_index(8)
                            .flex()
                            .items_center()
                            .gap(px(theme.spacing_sm))
                            .mt(px(theme.spacing_sm))
                            .cursor_pointer()
                            .child(
                                div()
                                    .size(px(16.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(if self.launch_at_login {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .bg(if self.launch_at_login {
                                        theme.accent
                                    } else {
                                        theme.surface
                                    })
                                    .text_size(px(theme.font_sm))
                                    .text_color(theme.background)
                                    .child(if self.launch_at_login { "\u{2713}" } else { "" }),
                            )
                            .child("Launch at login")
                            .on_click(
                                cx.listener(|this, _, _, cx| this.toggle_launch_at_login(cx)),
                            ),
                    )
                    .children(
                        self.launch_status
                            .clone()
                            .map(|status| div().text_color(theme.danger).child(status)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme.spacing_sm))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Keep Running When Closed"),
                    )
                    .child(div().text_color(theme.text_muted).child(
                        "Closing the main window keeps the app and the tray icon running. Quit exits.",
                    ))
                    .child(
                        div()
                            .id("keep-running")
                            .role(Role::CheckBox)
                            .aria_label("Keep Running When Closed")
                            .tab_index(9)
                            .flex()
                            .items_center()
                            .gap(px(theme.spacing_sm))
                            .mt(px(theme.spacing_sm))
                            .cursor_pointer()
                            .child(
                                div()
                                    .size(px(16.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(if keep_running {
                                        theme.accent
                                    } else {
                                        theme.border
                                    })
                                    .bg(if keep_running {
                                        theme.accent
                                    } else {
                                        theme.surface
                                    })
                                    .text_size(px(theme.font_sm))
                                    .text_color(theme.background)
                                    .child(if keep_running { "\u{2713}" } else { "" }),
                            )
                            .child("Keep running when closed")
                            .on_click(|_, _, cx| crate::actions::toggle_keep_running(cx)),
                    ),
            )
    }
}
