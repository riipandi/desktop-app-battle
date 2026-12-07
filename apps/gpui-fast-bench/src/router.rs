//! Routes and navigation history. Pure logic, no UI types, so it is tested without the
//! framework. GPUI 0.2.2 ships no router: this and the sidebar in `ui.rs` are hand-built.

/// A screen of the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Data,
    Files,
    Editor,
    Settings,
    About,
    /// Detail page of one `items` row.
    Item(i64),
}

impl Route {
    /// The sidebar entries, in order.
    pub const SIDEBAR: [Route; 6] = [
        Route::Home,
        Route::Data,
        Route::Files,
        Route::Editor,
        Route::Settings,
        Route::About,
    ];

    /// Parses `/`, `/data`, `/item/42`, ... (a leading slash is optional).
    pub fn parse(path: &str) -> Option<Route> {
        let path = path.trim().trim_matches('/');
        Some(match path {
            "" | "home" => Route::Home,
            "data" => Route::Data,
            "files" => Route::Files,
            "editor" => Route::Editor,
            "settings" => Route::Settings,
            "about" => Route::About,
            _ => Route::Item(path.strip_prefix("item/")?.parse().ok()?),
        })
    }

    pub fn path(self) -> String {
        match self {
            Route::Home => "/".into(),
            Route::Data => "/data".into(),
            Route::Files => "/files".into(),
            Route::Editor => "/editor".into(),
            Route::Settings => "/settings".into(),
            Route::About => "/about".into(),
            Route::Item(id) => format!("/item/{id}"),
        }
    }

    /// Label in the sidebar and title of the page.
    pub fn title(self) -> String {
        match self {
            Route::Home => "Home".into(),
            Route::Data => "Data".into(),
            Route::Files => "Files".into(),
            Route::Editor => "Editor".into(),
            Route::Settings => "Settings".into(),
            Route::About => "About".into(),
            Route::Item(id) => format!("Item {id}"),
        }
    }

    /// The sidebar entry that stays highlighted while this route is shown.
    pub fn section(self) -> Route {
        match self {
            Route::Item(_) => Route::Home,
            other => other,
        }
    }
}

/// Back/forward history. `go` drops the forward entries, like a browser.
#[derive(Debug)]
pub struct Router {
    entries: Vec<Route>,
    current: usize,
}

impl Router {
    pub fn new(start: Route) -> Self {
        Self {
            entries: vec![start],
            current: 0,
        }
    }

    pub fn current(&self) -> Route {
        self.entries[self.current]
    }

    pub fn can_go_back(&self) -> bool {
        self.current > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.current + 1 < self.entries.len()
    }

    /// Navigates to `route`. Returns false (and records nothing) when it is already shown.
    pub fn go(&mut self, route: Route) -> bool {
        if route == self.current() {
            return false;
        }
        self.entries.truncate(self.current + 1);
        self.entries.push(route);
        self.current += 1;
        true
    }

    pub fn back(&mut self) -> Option<Route> {
        self.can_go_back().then(|| {
            self.current -= 1;
            self.current()
        })
    }

    pub fn forward(&mut self) -> Option<Route> {
        self.can_go_forward().then(|| {
            self.current += 1;
            self.current()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip() {
        for route in Route::SIDEBAR.into_iter().chain([Route::Item(42)]) {
            assert_eq!(Route::parse(&route.path()), Some(route));
        }
        assert_eq!(Route::parse("item/7"), Some(Route::Item(7)));
        assert_eq!(Route::parse("/item/x"), None);
        assert_eq!(Route::parse("/nowhere"), None);
    }

    #[test]
    fn history_goes_back_and_forward_and_drops_forward_entries() {
        let mut router = Router::new(Route::Home);
        assert!(router.go(Route::Data));
        assert!(router.go(Route::Settings));
        assert!(!router.go(Route::Settings), "same route is not a new entry");
        assert_eq!(router.back(), Some(Route::Data));
        assert_eq!(router.back(), Some(Route::Home));
        assert_eq!(router.back(), None);
        assert_eq!(router.forward(), Some(Route::Data));
        assert!(router.go(Route::About));
        assert_eq!(
            router.forward(),
            None,
            "a new visit drops the forward entries"
        );
        assert_eq!(router.back(), Some(Route::Data));
    }
}
