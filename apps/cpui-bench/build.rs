//! Build-time facts for the About window: the git commit and the build profile.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    // A commit appends to the HEAD reflog; `.git/HEAD` itself changes only on a branch switch.
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");

    let git = Command::new("git")
        .args(["rev-parse", "--short=9", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=BENCH_GIT={git}");

    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "unknown".into());
    println!("cargo:rustc-env=BENCH_PROFILE={profile}");
}
