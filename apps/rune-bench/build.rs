//! Build info for the About window: git commit, rustc version, and the pinned Rune revision
//! (read from this crate's Cargo.toml so it cannot drift from the real pin).

use std::process::Command;

fn run(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=build.rs");
    // A commit appends to the HEAD reflog.
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    let rev = std::fs::read_to_string("Cargo.toml")
        .ok()
        .and_then(|toml| {
            let line = toml.lines().find(|l| l.starts_with("rune = {"))?;
            let tail = line.split("rev = \"").nth(1)?;
            Some(tail.split('"').next()?.to_string())
        })
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=BENCH_RUNE_REV={rev}");
    println!(
        "cargo:rustc-env=BENCH_RUNE_SHORT={}",
        rev.get(..7).unwrap_or(&rev)
    );
    println!(
        "cargo:rustc-env=BENCH_GIT_SHA={}",
        run("git", &["rev-parse", "--short=9", "HEAD"])
    );
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    println!("cargo:rustc-env=BENCH_RUSTC={}", run(&rustc, &["-V"]));
}
