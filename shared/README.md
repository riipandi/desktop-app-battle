# Shared source

Files here are written once and copied **unchanged** into each app, so the three apps run the same
code and the comparison stays fair. They are plain Rust with no dependencies beyond `std`: no
framework types, no crates. Apps are separate crates (see `AGENTS.md`), so the files are copied, not
linked.

| File            | Copy to                              | What it does                                                              |
| --------------- | ------------------------------------ | ------------------------------------------------------------------------- |
| `term_input.rs` | `apps/<key>-bench/src/term_input.rs` | Key, paste, and mouse encoder for the embedded terminal (KI-026), item 19 |

## Use

1. Copy the file: `cp shared/term_input.rs apps/<key>-bench/src/term_input.rs`.
2. Add `mod term_input;` to the app. Do not edit the copy. If it needs a change, change it here,
   run the tests, and copy it into all three apps in the same batch.
3. Run `make check-shared`. `scripts/check-shared.sh` compares each copy with `shared/` by SHA-256
   and fails if one differs. It prints "no copies yet" while no app has one.

The module doc comment in `term_input.rs` explains how to map an app's key and mouse events to its
types.

## Tests

The unit tests live in the shared file. `term-input-check/` is a tiny crate that points its library
at `../term_input.rs` (it is not a workspace member and not an app), so they run without a
framework:

```sh
cargo test --manifest-path shared/term-input-check/Cargo.toml
```

The root `rustfmt.toml` applies to the copies, so `cargo fmt` in an app leaves them unchanged. Keep
the file formatted (`cargo fmt --manifest-path shared/term-input-check/Cargo.toml`) before copying.
