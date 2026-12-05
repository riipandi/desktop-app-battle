//! `battle-rune://` links: `battle-rune://row/<id>` opens that row's page and `battle-rune://route/<path>` goes to
//! a route (`battle-rune://route/data`, `battle-rune://route/item/7`). Rune ships the pieces: `single_instance`
//! makes the second launch hand its links to the first process and exit, `App::on_open_url` receives
//! the links (from the system when the app is bundled, from a per-user socket otherwise), and
//! `url_schemes` says which arguments are links. Registering the scheme with the system needs the
//! bundled app (`Info.plist`), which is the packaging stage.

use rune::Tx;

use crate::app::State;
use crate::router::Route;

pub const SCHEME: &str = "battle-rune";
pub const APP_ID: &str = "dev.battle.rune";

/// Where a link goes.
#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    Row(i64),
    Route(Route),
    /// `battle-rune://action/open-window` (the Dock menu).
    OpenWindow,
}

/// `battle-rune://row/42` and `battle-rune://route/<path>`; anything else (another scheme, a missing or bad id,
/// an unknown route) is `None`.
pub fn parse(url: &str) -> Option<Link> {
    let rest = url.strip_prefix(SCHEME)?.strip_prefix("://")?;
    let rest = rest.split(['?', '#']).next()?;
    let (kind, tail) = rest.split_once('/')?;
    match kind {
        "row" => tail.trim_matches('/').parse().ok().map(Link::Row),
        "route" => Route::parse(tail).map(Link::Route),
        "action" => (tail.trim_matches('/') == "open-window").then_some(Link::OpenWindow),
        _ => None,
    }
}

/// `App::on_open_url`: shows the window and goes where the link says.
pub fn open_url(s: &mut State, url: &str, tx: &mut Tx) {
    let Some(link) = parse(url) else {
        log::warn!("open url {url}: not a valid link");
        s.notice = "Could not open the link.".into();
        return;
    };
    match link {
        Link::Row(id) => s.navigate(Route::Item(id), tx),
        Link::Route(route) => s.navigate(route, tx),
        Link::OpenWindow => {
            s.open_child(tx);
        }
    }
    log::info!("open url {url}: route {}", s.route().path());
    if let Some(handle) = s.handle.clone() {
        crate::show_window(&handle);
    }
}

/// `App::on_open_files`: files the system opens with the app (Finder, `open -a`, the Dock icon).
/// A CSV or Markdown file opens on the Files page; a `.json` file is imported as rows.
pub fn open_files(s: &mut State, paths: &[std::path::PathBuf], tx: &mut Tx) {
    if s.open_dropped(paths, tx) {
        log::info!("open files {paths:?}: route {}", s.route().path());
    } else {
        s.import_dropped(paths);
        log::info!("open files {paths:?}: imported or ignored");
    }
    if let Some(handle) = s.handle.clone() {
        crate::show_window(&handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_routes_parse_and_everything_else_is_refused() {
        assert_eq!(parse("battle-rune://row/42"), Some(Link::Row(42)));
        assert_eq!(parse("battle-rune://row/42/"), Some(Link::Row(42)));
        assert_eq!(parse("battle-rune://row/7?x=1#top"), Some(Link::Row(7)));
        assert_eq!(
            parse("battle-rune://route/data"),
            Some(Link::Route(Route::Data))
        );
        assert_eq!(
            parse("battle-rune://action/open-window"),
            Some(Link::OpenWindow)
        );
        assert_eq!(
            parse("battle-rune://route/item/9"),
            Some(Link::Route(Route::Item(9)))
        );
        for bad in [
            "battle-rune://row/abc",
            "battle-rune://row/",
            "battle-rune://route/nowhere",
            "battle-rune://other/1",
            "battle://row/1",
            "battle-rune://action/format-disk",
            "other://row/1",
            "battle:row/1",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_row_link_opens_the_item_page_and_a_bad_one_says_so() {
        let mut s = State::new(std::sync::Arc::default(), None);
        open_url(&mut s, "battle-rune://row/12", &mut Tx::default());
        assert_eq!(s.route(), Route::Item(12));
        open_url(&mut s, "battle-rune://route/files", &mut Tx::default());
        assert_eq!(s.route(), Route::Files);
        open_url(&mut s, "battle-rune://row/x", &mut Tx::default());
        assert_eq!(s.route(), Route::Files, "a bad link goes nowhere");
        assert_eq!(s.notice, "Could not open the link.");
    }
}
