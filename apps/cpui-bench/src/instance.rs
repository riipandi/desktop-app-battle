//! Single instance and deep links.
//!
//! A second launch finds the first one through a Unix socket in the user's temporary folder,
//! tells it to come forward (and which `battle-cpui://` link to open, if any) and exits. The same
//! `battle-cpui://row/<id>` and `battle-cpui://route/<path>` links also arrive from the system as an Apple
//! event (`kInternetEventClass`/`kAEGetURL`) once the app is a bundle that declares the scheme
//! (`CFBundleURLTypes`, done at the packaging stage): `links::install` registers the handler;
//! checked from a packaged bundle with `open -a` (docs/research/cpui.md). Files opened with the
//! app arrive as `odoc` events and are queued as `file <path>`. cpui has none of these features.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use cpui::Waker;

use crate::router::Route;

/// Longest line the socket accepts.
const MAX_LINE: usize = 2_048;

/// Where a `battle-cpui://` link goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// `battle-cpui://row/<id>`: the row's detail page.
    Row(i64),
    /// `battle-cpui://route/<path>`: a route of the main window, such as `data` or `item/7`.
    Route(Route),
}

/// Parses a link; anything that is not exactly one of the two forms is refused.
pub fn parse_link(url: &str) -> Option<Link> {
    let rest = url.trim().strip_prefix("battle-cpui://")?;
    let rest = rest.split(['?', '#']).next()?.trim_end_matches('/');
    if let Some(id) = rest.strip_prefix("row/") {
        return id.parse::<i64>().ok().filter(|id| *id > 0).map(Link::Row);
    }
    let path = rest.strip_prefix("route/")?;
    Route::parse(&format!("/{path}")).map(Link::Route)
}

/// Links that arrived and have not been handled: pushed by the socket thread and the Apple event
/// handler, taken by the UI thread.
static PENDING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static WAKER: Mutex<Option<Waker>> = Mutex::new(None);

pub fn set_waker(waker: Waker) {
    if let Ok(mut slot) = WAKER.lock() {
        *slot = Some(waker);
    }
}

/// Queues a link (or `focus`, for a launch without one) and wakes the app.
pub fn push(line: String) {
    if let Ok(mut pending) = PENDING.lock()
        && pending.len() < 16
    {
        pending.push_back(line);
    }
    if let Ok(slot) = WAKER.lock()
        && let Some(waker) = slot.as_ref()
    {
        waker.wake();
    }
}

pub fn take_pending() -> Vec<String> {
    PENDING
        .lock()
        .map(|mut pending| pending.drain(..).collect())
        .unwrap_or_default()
}

/// The socket of this user's instance of the app.
pub fn socket_path() -> PathBuf {
    let uid = std::fs::metadata(std::env::temp_dir()).map_or(0, |_| {
        // SAFETY: `getuid` has no arguments and cannot fail.
        unsafe { libc::getuid() }
    });
    std::env::temp_dir().join(format!("battle-cpui-{uid}.sock"))
}

pub enum Claim {
    /// This process is the first: serve the socket.
    First(UnixListener),
    /// Another instance answered and was told to come forward.
    Second,
}

/// Becomes the first instance, or tells the running one about this launch (`lines` are what to
/// send: `focus`, or `open <url>` for a link).
pub fn claim(path: &Path, lines: &[String]) -> std::io::Result<Claim> {
    if let Ok(mut stream) = UnixStream::connect(path) {
        for line in lines {
            writeln!(stream, "{line}")?;
        }
        return Ok(Claim::Second);
    }
    // Nobody listens: a stale socket from a crashed run, or none at all.
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(Claim::First(listener))
}

/// What a line from the socket asks for: `focus`, `open <link>` (only a link `parse_link` accepts
/// is queued) and `file <absolute path>`.
pub fn handle_line(line: &str) -> Option<String> {
    let line = line.trim();
    if line == "focus" {
        return Some("focus".into());
    }
    if line
        .strip_prefix("file ")
        .is_some_and(|path| path.starts_with('/'))
    {
        return Some(line.into());
    }
    let url = line.strip_prefix("open ")?;
    parse_link(url).map(|_| format!("open {url}"))
}

/// Serves the socket on a thread: every valid line comes forward as a pending link.
pub fn serve(listener: UnixListener) {
    let _ = std::thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.take_limit());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                    if let Some(pending) = handle_line(&line) {
                        push(pending);
                    }
                    line.clear();
                }
            }
        });
}

trait TakeLimit: std::io::Read + Sized {
    fn take_limit(self) -> std::io::Take<Self> {
        self.take(MAX_LINE as u64)
    }
}

impl TakeLimit for UnixStream {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_link_forms_are_accepted() {
        assert_eq!(parse_link("battle-cpui://row/42"), Some(Link::Row(42)));
        assert_eq!(
            parse_link("battle-cpui://row/42/?x=1#y"),
            Some(Link::Row(42))
        );
        assert_eq!(
            parse_link("battle-cpui://route/data"),
            Some(Link::Route(Route::Data))
        );
        assert_eq!(
            parse_link("battle-cpui://route/item/7"),
            Some(Link::Route(Route::Item(7)))
        );
        for bad in [
            "battle-cpui://row/0",
            "battle-cpui://row/-3",
            "battle-cpui://row/abc",
            "battle-cpui://route/nope",
            "battle-cpui://other/1",
            "https://row/1",
            "battle-cpui://",
            "row/1",
        ] {
            assert_eq!(parse_link(bad), None, "{bad}");
        }
    }

    #[test]
    fn socket_lines_are_filtered() {
        assert_eq!(
            handle_line("file /tmp/a b.csv\n").as_deref(),
            Some("file /tmp/a b.csv")
        );
        assert_eq!(handle_line("file a.csv"), None);
        assert_eq!(handle_line("focus\n"), Some("focus".into()));
        assert_eq!(
            handle_line("open battle-cpui://row/9\n"),
            Some("open battle-cpui://row/9".into())
        );
        assert_eq!(handle_line("open file:///etc/passwd"), None);
        assert_eq!(handle_line("quit"), None);
    }

    #[test]
    fn a_second_launch_reaches_the_first_through_the_socket() {
        let dir = std::env::temp_dir().join(format!("cpui-instance-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.sock");
        let Claim::First(listener) = claim(&path, &[]).unwrap() else {
            panic!("the first claim wins");
        };
        // A stale file with nobody listening is replaced, and the permissions are private.
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let accept = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut lines = Vec::new();
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                lines.push(line);
            }
            lines
        });
        let second = claim(&path, &["focus".into(), "open battle-cpui://row/5".into()]).unwrap();
        assert!(matches!(second, Claim::Second));
        assert_eq!(
            accept.join().unwrap(),
            ["focus", "open battle-cpui://row/5"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_dead_socket_file_does_not_block_the_next_launch() {
        let dir = std::env::temp_dir().join(format!("cpui-instance-stale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.sock");
        drop(UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        assert!(matches!(claim(&path, &[]).unwrap(), Claim::First(_)));
        let _ = std::fs::remove_dir_all(dir);
    }
}
