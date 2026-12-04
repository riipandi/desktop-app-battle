//! Screen routing: the routes of the main window, their paths (`/data`, `/item/42`) and a
//! back/forward history. cpui ships no router, only `sidebar_item` for the sidebar rows, so this
//! is hand-built: a list of visited routes and a position in it.

use cpui::IconName;

/// A screen of the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Home,
    Data,
    Files,
    Editor,
    Settings,
    About,
    /// Detail of one row of the list, `/item/<id>`.
    Item(i64),
}

/// The sidebar entries, in order. A detail route highlights the entry it belongs to (Home).
pub const SIDEBAR: [Route; 6] = [
    Route::Home,
    Route::Data,
    Route::Files,
    Route::Editor,
    Route::Settings,
    Route::About,
];

impl Route {
    /// `/`, `/data`, `/item/42`. A trailing slash, a query and a fragment are ignored.
    pub fn parse(path: &str) -> Option<Route> {
        let path = path.split(['?', '#']).next().unwrap_or("");
        let path = path.trim_end_matches('/');
        Some(match path {
            "" | "/home" => Route::Home,
            "/data" => Route::Data,
            "/files" => Route::Files,
            "/editor" => Route::Editor,
            "/settings" => Route::Settings,
            "/about" => Route::About,
            other => Route::Item(other.strip_prefix("/item/")?.parse().ok()?),
        })
    }

    #[cfg(test)]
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

    /// Sidebar label and window-level name of the route.
    pub fn title(self) -> &'static str {
        match self {
            Route::Home => "Home",
            Route::Data => "Data",
            Route::Files => "Files",
            Route::Editor => "Editor",
            Route::Settings => "Settings",
            Route::About => "About",
            Route::Item(_) => "Item",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Route::Home | Route::Item(_) => IconName::Home,
            Route::Data => IconName::Database,
            Route::Files => IconName::Folder,
            Route::Editor => IconName::Code,
            Route::Settings => IconName::Settings,
            Route::About => IconName::Info,
        }
    }

    /// The sidebar entry this route is shown under.
    pub fn section(self) -> Route {
        match self {
            Route::Item(_) => Route::Home,
            other => other,
        }
    }
}

/// Visited routes with a position: `back` and `forward` move it, `navigate` drops what was ahead.
#[derive(Debug, Clone, PartialEq)]
pub struct Router {
    history: Vec<Route>,
    position: usize,
}

impl Router {
    pub fn new(start: Route) -> Router {
        Router {
            history: vec![start],
            position: 0,
        }
    }

    pub fn current(&self) -> Route {
        self.history[self.position]
    }

    /// Goes to `route`. Returns false (and records nothing) when it is already shown.
    pub fn navigate(&mut self, route: Route) -> bool {
        if route == self.current() {
            return false;
        }
        self.history.truncate(self.position + 1);
        self.history.push(route);
        self.position += 1;
        true
    }

    pub fn can_go_back(&self) -> bool {
        self.position > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.position + 1 < self.history.len()
    }

    pub fn back(&mut self) -> bool {
        let can = self.can_go_back();
        if can {
            self.position -= 1;
        }
        can
    }

    pub fn forward(&mut self) -> bool {
        let can = self.can_go_forward();
        if can {
            self.position += 1;
        }
        can
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.history.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip() {
        for route in SIDEBAR.into_iter().chain([Route::Item(42)]) {
            assert_eq!(Route::parse(&route.path()), Some(route), "{route:?}");
        }
        assert_eq!(Route::parse("/data/"), Some(Route::Data));
        assert_eq!(Route::parse("/item/7?x=1#top"), Some(Route::Item(7)));
        assert_eq!(Route::parse("/item/x"), None);
        assert_eq!(Route::parse("/nope"), None);
    }

    #[test]
    fn back_and_forward_walk_the_history() {
        let mut router = Router::new(Route::Home);
        assert!(!router.back() && !router.forward());
        router.navigate(Route::Data);
        router.navigate(Route::Settings);
        assert!(!router.navigate(Route::Settings), "same route: no entry");
        assert_eq!(router.len(), 3);
        assert!(router.back());
        assert_eq!(router.current(), Route::Data);
        assert!(router.forward());
        assert_eq!(router.current(), Route::Settings);
        // Navigating after going back drops the forward entries.
        router.back();
        router.navigate(Route::About);
        assert!(!router.can_go_forward());
        assert_eq!(router.len(), 3);
        assert!(router.back() && router.back());
        assert_eq!(router.current(), Route::Home);
    }

    #[test]
    fn a_detail_route_belongs_to_home() {
        assert_eq!(Route::Item(3).section(), Route::Home);
        assert_eq!(Route::Files.section(), Route::Files);
    }
}
