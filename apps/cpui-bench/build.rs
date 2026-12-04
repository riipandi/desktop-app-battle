//! Build-time facts for the About window: the git commit, the build profile, and the pinned
//! cpui revision, read from `Cargo.toml` so the About text cannot drift from the pin.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=../../.git/HEAD");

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

    let manifest = std::fs::read_to_string("Cargo.toml").unwrap_or_default();
    let rev = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("cpui = "))
        .and_then(|line| line.split("rev = \"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or("unknown");
    println!("cargo:rustc-env=BENCH_CPUI_REV={rev}");
}
