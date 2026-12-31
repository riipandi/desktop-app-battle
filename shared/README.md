# Shared source

Files here are written once and copied **unchanged** into each app, so the apps run the same
code and the comparison stays fair. They are plain Rust with no framework types and no crates beyond
`std`, except `app_log.rs`, which implements the `log` facade, and `launch_events.rs`, which uses
`objc2` on macOS (the same versions resolve in every app). Apps are separate crates (see
`AGENTS.md`), so the files are copied, not linked.

| File               | Copy to                                 | What it does                                                                                                                                |
| ------------------ | --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `term_input.rs`    | `apps/<key>-bench/src/term_input.rs`    | Key, paste, and mouse encoder for the embedded terminal (KI-026), item 19                                                                   |
| `app_log.rs`       | `apps/<key>-bench/src/app_log.rs`       | App data and log folders (`APP_DATA_DIR`, `APP_LOG_DIR`) and the file logger                                                                |
| `launch_events.rs` | `apps/<key>-bench/src/launch_events.rs` | Reads the link or file a second process was launched for, so it can pass it on (KI-164); no unit tests, checked with two copies of a bundle |
| `scatter_view.rs`  | `apps/<key>-bench/src/scatter_view.rs`  | The pan and zoom path of `chart-interact`, so every app draws the same points (KI-166)                                                      |
| `workload.rs`      | `apps/<key>-bench/src/workload.rs`      | The fixed work of the scenarios: sizes, positions, texts and the scroll path (KI-167)                                                       |
| `swipe.rs`         | `apps/<key>-bench/src/swipe.rs`         | Back and forward by a two-finger swipe, from scroll deltas (KI-177)                                                                         |

## Use

1. Copy the file: `cp shared/term_input.rs apps/<key>-bench/src/term_input.rs`.
2. Add `mod term_input;` to the app. Do not edit the copy. If it needs a change, change it here,
   run the tests, and copy it into every app in the same batch.
3. Run `make check-shared`. `scripts/check-shared.sh` compares each copy with `shared/` by SHA-256
   and fails if one differs. It prints "no copies yet" while no app has one.

The module doc comment in `term_input.rs` explains how to map an app's key and mouse events to its
types.

## Tests

The unit tests live in the shared files (`launch_events.rs` has none). `term-input-check/` and
`app-log-check/` are tiny crates that point their library at the shared file (not workspace members
and not apps), so they run without a framework:

```sh
cargo test --manifest-path shared/term-input-check/Cargo.toml
cargo test --manifest-path shared/app-log-check/Cargo.toml
```

The root `rustfmt.toml` applies to the copies, so `cargo fmt` in an app leaves them unchanged. Keep
the file formatted (`cargo fmt --manifest-path shared/term-input-check/Cargo.toml`) before copying.
