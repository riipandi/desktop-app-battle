//! Parts of the app that talk to the system outside the window: single instance and deep links
//! (phase 2 item 9), the launch-at-login item (item 10) and the Keychain (item 11). GPUI Fast
//! has an open-URL callback, the URL scheme registration and a credential store keyed by URL
//! (`App::write_credentials`, not used here), but no single instance and no login item. The app
//! uses a local socket, a LaunchAgent plist and `security-framework`. The logic is plain `std`
//! and is tested without a window; the Dock badge and menu are in `platform.rs` and `main.rs`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

/// URL scheme of the deep links.
pub const SCHEME: &str = "battle-gpui-fast";
/// Label of the launch-at-login item and the name of its LaunchAgent file.
pub const AGENT_LABEL: &str = "dev.battle.gpui-fast";
/// Keychain service and account of the dummy API token (Settings).
pub const KEYCHAIN_SERVICE: &str = "dev.battle.gpui-fast";
pub const KEYCHAIN_ACCOUNT: &str = "api-token";

/// Where a deep link goes.
#[derive(Debug, PartialEq, Eq)]
pub enum DeepLink {
    /// `battle-gpui-fast://row/<id>`: the detail page of that row.
    Row(i64),
    /// `battle-gpui-fast://route/<path>`: any route (`/data`, `/item/7`).
    Route(String),
}

/// Reads a `battle-gpui-fast://` URL; anything else (another scheme, a missing or bad id) is `None`.
pub fn parse_deep_link(url: &str) -> Option<DeepLink> {
    let rest = url.strip_prefix(SCHEME)?.strip_prefix("://")?;
    let rest = rest.trim_end_matches('/');
    if let Some(id) = rest.strip_prefix("row/") {
        return id
            .parse::<i64>()
            .ok()
            .filter(|id| *id >= 1)
            .map(DeepLink::Row);
    }
    let path = rest.strip_prefix("route")?;
    (path.is_empty() || path.starts_with('/')).then(|| {
        DeepLink::Route(if path.is_empty() {
            "/".to_string()
        } else {
            path.to_string()
        })
    })
}

/// The path in a `file://` URL (what macOS passes for a file opened with the app), with
/// `%XX` escapes decoded. Anything else is `None`.
pub fn file_from_url(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    // `file://localhost/x` and `file:///x` both name `/x`.
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = rest.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let path = PathBuf::from(String::from_utf8(out).ok()?);
    path.is_absolute().then_some(path)
}

/// The socket the first instance listens on (one per user).
pub fn socket_path() -> PathBuf {
    std::env::temp_dir().join(format!("battle-gpui-fast-{}.sock", unsafe {
        libc::getuid()
    }))
}

/// What `claim_instance` found.
pub enum Instance {
    /// This process is the first one and owns the socket.
    Primary(UnixListener),
    /// Another instance is running and got the message; this process should exit.
    Secondary,
}

/// Becomes the first instance, or tells the running one (`message`, one line: `focus` or a
/// `battle-gpui-fast://` URL) and reports `Secondary`. A socket file left by a crashed instance is
/// replaced.
pub fn claim_instance(path: &Path, message: &str) -> std::io::Result<Instance> {
    if let Ok(mut stream) = UnixStream::connect(path) {
        writeln!(stream, "{message}")?;
        return Ok(Instance::Secondary);
    }
    std::fs::remove_file(path).ok();
    Ok(Instance::Primary(UnixListener::bind(path)?))
}

/// Reads the messages of later instances on a thread and forwards each line.
pub fn listen(listener: UnixListener, sender: async_channel::Sender<String>) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if sender.send_blocking(line).is_err() {
                    return;
                }
            }
        }
    });
}

/// `~/Library/LaunchAgents/dev.battle.gpui-fast.plist`.
pub fn agent_path(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{AGENT_LABEL}.plist"))
}

pub fn launch_at_login(home: &Path) -> bool {
    agent_path(home).is_file()
}

/// Adds or removes the LaunchAgent that starts `exe` when the user logs in. It is not loaded
/// with `launchctl`: macOS reads the folder at the next login.
pub fn set_launch_at_login(home: &Path, exe: &Path, on: bool) -> std::io::Result<()> {
    let path = agent_path(home);
    if !on {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    std::fs::write(
        path,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\
             \t<key>Label</key>\n\t<string>{AGENT_LABEL}</string>\n\
             \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\
             \t<key>RunAtLoad</key>\n\t<true/>\n\
             </dict>\n</plist>\n",
            escape(&exe.to_string_lossy())
        ),
    )
}

/// The home folder, from `$HOME`.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
pub fn keychain_set(token: &str) -> Result<(), String> {
    security_framework::passwords::set_generic_password(
        KEYCHAIN_SERVICE,
        KEYCHAIN_ACCOUNT,
        token.as_bytes(),
    )
    .map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
pub fn keychain_get() -> Result<Option<String>, String> {
    match security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        // errSecItemNotFound
        Err(error) if error.code() == -25300 => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(target_os = "macos")]
pub fn keychain_delete() -> Result<(), String> {
    match security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
    {
        Ok(()) => Ok(()),
        Err(error) if error.code() == -25300 => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn keychain_set(_: &str) -> Result<(), String> {
    Err("secure storage is only wired on macOS".into())
}

#[cfg(not(target_os = "macos"))]
pub fn keychain_get() -> Result<Option<String>, String> {
    Err("secure storage is only wired on macOS".into())
}

#[cfg(not(target_os = "macos"))]
pub fn keychain_delete() -> Result<(), String> {
    Err("secure storage is only wired on macOS".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gpui-fast-bench-int-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    #[test]
    fn deep_links_name_a_row_or_a_route() {
        assert_eq!(
            parse_deep_link("battle-gpui-fast://row/42"),
            Some(DeepLink::Row(42))
        );
        assert_eq!(
            parse_deep_link("battle-gpui-fast://row/42/"),
            Some(DeepLink::Row(42))
        );
        assert_eq!(
            parse_deep_link("battle-gpui-fast://route/item/7"),
            Some(DeepLink::Route("/item/7".into()))
        );
        assert_eq!(
            parse_deep_link("battle-gpui-fast://route"),
            Some(DeepLink::Route("/".into()))
        );
        for bad in [
            "battle-gpui-fast://row/",
            "battle-gpui-fast://row/abc",
            "battle-gpui-fast://row/0",
            "battle-gpui-fast://row/-3",
            "battle-gpui-fast://routes/data",
            // The plain scheme is no longer handled: each app has its own.
            "battle://row/1",
            "battle-gpui-fast:row/1",
            "https://row/1",
            "",
        ] {
            assert_eq!(parse_deep_link(bad), None, "{bad}");
        }
    }

    #[test]
    fn file_urls_become_paths() {
        assert_eq!(
            file_from_url("file:///tmp/a%20b/data.csv"),
            Some(PathBuf::from("/tmp/a b/data.csv"))
        );
        assert_eq!(
            file_from_url("file://localhost/tmp/doc.md"),
            Some(PathBuf::from("/tmp/doc.md"))
        );
        for bad in [
            "battle-gpui-fast://row/1",
            "file://relative",
            "file:///tmp/%zz",
            "",
        ] {
            assert_eq!(file_from_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_second_instance_tells_the_first_and_a_stale_socket_is_replaced() {
        let dir = temp("socket");
        let path = dir.join("a.sock");
        let Instance::Primary(listener) = claim_instance(&path, "focus").expect("claim") else {
            panic!("the first claim is the primary");
        };
        let (sender, receiver) = async_channel::unbounded();
        listen(listener, sender);
        assert!(matches!(
            claim_instance(&path, "battle-gpui-fast://row/9").expect("claim"),
            Instance::Secondary
        ));
        assert_eq!(
            receiver.recv_blocking().expect("message"),
            "battle-gpui-fast://row/9"
        );

        // A socket file that nothing listens on (the instance crashed) does not block a start.
        let stale = dir.join("b.sock");
        drop(UnixListener::bind(&stale).expect("bind"));
        assert!(stale.exists());
        assert!(matches!(
            claim_instance(&stale, "focus").expect("claim"),
            Instance::Primary(_)
        ));
    }

    #[test]
    fn the_launch_agent_is_written_and_removed() {
        let home = temp("agent");
        assert!(!launch_at_login(&home));
        set_launch_at_login(
            &home,
            Path::new("/Applications/Battle & <GPUI Fast>/gpui-fast-bench"),
            true,
        )
        .expect("write");
        assert!(launch_at_login(&home));
        let plist = std::fs::read_to_string(agent_path(&home)).expect("read");
        assert!(plist.contains("<string>dev.battle.gpui-fast</string>"));
        assert!(plist.contains("Battle &amp; &lt;GPUI Fast&gt;"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        set_launch_at_login(&home, Path::new("/x"), false).expect("remove");
        assert!(!launch_at_login(&home));
        // Removing it twice is not an error.
        set_launch_at_login(&home, Path::new("/x"), false).expect("remove again");
    }

    /// Writes to the real login Keychain, which can show a permission prompt: run by hand.
    #[test]
    #[ignore = "touches the login Keychain (may prompt); run with --ignored"]
    fn the_token_round_trips_through_the_keychain() {
        keychain_delete().expect("clean");
        assert_eq!(keychain_get().expect("read"), None);
        keychain_set("dummy-token-123").expect("store");
        assert_eq!(
            keychain_get().expect("read").as_deref(),
            Some("dummy-token-123")
        );
        keychain_delete().expect("delete");
        assert_eq!(keychain_get().expect("read"), None);
    }
}
