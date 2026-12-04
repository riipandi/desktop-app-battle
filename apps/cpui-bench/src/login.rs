//! "Launch at login" without a bundle: a LaunchAgent property list in `~/Library/LaunchAgents`
//! that runs this executable when the user logs in. launchd reads that folder at login, so
//! writing or deleting the file is the whole toggle (no `launchctl` call). The modern way,
//! `SMAppService.mainApp`, needs the installed bundle and is not used here. cpui has no
//! login-item API.

use std::path::{Path, PathBuf};

/// The agent's label and file name.
pub const LABEL: &str = "dev.battle.cpui";

/// `~/Library/LaunchAgents`.
pub fn agents_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Library/LaunchAgents")
}

fn plist_path(dir: &Path) -> PathBuf {
    dir.join(format!("{LABEL}.plist"))
}

/// Whether the agent file exists.
pub fn enabled(dir: &Path) -> bool {
    plist_path(dir).is_file()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The property list that starts `exe` at login.
pub fn plist(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>Label</key>\n\t<string>{LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         \t<key>LimitLoadToSessionType</key>\n\t<string>Aqua</string>\n\
         </dict>\n</plist>\n",
        escape(&exe.to_string_lossy())
    )
}

/// Turns the login item on (writes the file) or off (removes it).
pub fn set(dir: &Path, exe: &Path, on: bool) -> std::io::Result<()> {
    let path = plist_path(dir);
    if on {
        std::fs::create_dir_all(dir)?;
        std::fs::write(&path, plist(exe))
    } else {
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toggle_writes_and_removes_a_valid_property_list() {
        let dir = std::env::temp_dir().join(format!("cpui-login-test-{}", std::process::id()));
        let exe = Path::new("/Applications/Battle CPUI.app/Contents/MacOS/cpui <&> bench");
        assert!(!enabled(&dir));
        set(&dir, exe, true).unwrap();
        assert!(enabled(&dir));
        let text = std::fs::read_to_string(plist_path(&dir)).unwrap();
        assert!(text.contains("<string>dev.battle.cpui</string>"));
        assert!(
            text.contains("cpui &lt;&amp;&gt; bench"),
            "the path is escaped"
        );
        if cfg!(target_os = "macos") {
            let lint = std::process::Command::new("plutil")
                .args(["-lint"])
                .arg(plist_path(&dir))
                .output()
                .unwrap();
            assert!(
                lint.status.success(),
                "{}",
                String::from_utf8_lossy(&lint.stdout)
            );
        }
        set(&dir, exe, false).unwrap();
        assert!(!enabled(&dir));
        // Turning it off twice is not an error.
        set(&dir, exe, false).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
