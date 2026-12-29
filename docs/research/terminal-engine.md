# Terminal engine and chart drawing APIs

Shared decision for phase 2 item 19 (Terminal window) and item 18 (Charts window). All three
apps (`rune`, `cpui`, `gpui`) use the same terminal engine at the same pin. Paths under
`vendor/rio/` are the shallow clone at `dfe1937abd9303349435f254583a2a32c619265c` (2026-12-01,
workspace version 0.6.0, not released). Paths written as `rio-vt-0.5.32/...` are in the crates.io
source, `~/.cargo/registry/src/index.crates.io-*/rio-vt-0.5.32/`. The chart sections cite
`~/.cargo/registry/src/index.crates.io-*/gpui-0.2.2/src/` as `gpui-0.2.2/src/...`.

> **Update 2026-12-30:** `rio-vt` 0.6.0 is on crates.io and every app uses it (KI-027). The text
> below is the research of 2026-12-04 on 0.5.32. What changed for the apps: `FairMutex` is now
> `TerminalLock`, the PTY has separate reader and writer threads, and `rio_vt::paste` exists
> (`rio-vt-0.6.0/src/paste.rs:105`; not used). Key and mouse encoders are still missing (KI-026).

## Summary

- **Recommendation: Rio-VT from crates.io, `rio-vt = "=0.5.32"`, default features.** One
  dependency covers the grid, the parser, scrollback, selection, resize/reflow, and the PTY.
- It builds and runs on this machine (macOS arm64, rustc 1.100.1): a throwaway crate spawned a PTY,
  parsed true color, bold, underline, and wide characters, resized, and shut down.
- Not in `rio-vt` 0.5.32: key encoding, mouse-report encoding, and bracketed-paste encoding. The
  first two live in `librio` (`vendor/rio/librio/src/key.rs`, `lib.rs:780`), which is not on
  crates.io; `rio_vt::paste` exists only at git HEAD (no `paste.rs` in 0.5.32). The apps share one
  encoder, `shared/term_input.rs` (spec in "Gotchas"), copied unchanged into each app.
- libghostty-vt was not evaluated, because Rio-VT builds (AGENTS.md allows the fallback only when it
  does not). Zig 0.17.1 is already installed at `/opt/homebrew/bin/zig`; nothing was installed.
- Chart drawing: all three frameworks can draw lines, filled polygons, and rounded rectangles in a
  custom element. Gradients: Rune and GPUI yes, CPUI no. Trackpad pinch: only Rune has an event
  (see KI-024, KI-025).

## Version/commit

| Item                 | Value                                                                                                          |
| -------------------- | -------------------------------------------------------------------------------------------------------------- |
| Crate                | `rio-vt` (docs: <https://rioterm.com/docs/rio-vt>)                                                             |
| Pin                  | `=0.5.32`, published 2026-11-15 (crates.io API, `rio-vt/versions`)                                             |
| Repo HEAD cloned     | `dfe1937abd9303349435f254583a2a32c619265c`, version 0.6.0, unpublished (`vendor/rio/Cargo.toml:25`)            |
| `librio`             | Not on crates.io; C ABI for Swift/C; Rust users are told to use Rio-VT (<https://rioterm.com/docs/librio>)     |
| License              | MIT (`vendor/rio/rio-vt/Cargo.toml`, crates.io metadata)                                                       |
| Pulled in by default | `teletypewriter` 0.5.32 (PTY) and `corcovado` 0.5.32 (poll loop), both re-exported (`rio-vt/src/lib.rs:25-28`) |

Why the crates.io version and not the git rev: AGENTS.md pins exact versions and uses git revs only
when needed. 0.5.32 has everything the Terminal window needs. HEAD differs from 0.5.32 in ways that
matter for code written against the README, which describes HEAD:

| Area                     | 0.5.32 (use this)                                                       | Git HEAD (0.6.0)                                                               |
| ------------------------ | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| Terminal lock            | `rio_vt::event::sync::FairMutex` (`rio-vt-0.5.32/src/event/sync.rs:11`) | `TerminalLock` with demand hand-off (`vendor/rio/rio-vt/src/event/sync.rs:36`) |
| `Msg` variants           | `Input`, `Shutdown`, `Resize`                                           | adds `Reply` (`vendor/rio/rio-vt/src/event/mod.rs:98`)                         |
| PTY threads              | one reader/writer `Machine` loop                                        | separate reader and writer threads (`rio-vt/src/performer/mod.rs:155-160`)     |
| `EventListener::event()` | not required (compiled without it)                                      | README says required; trait has all defaults (`event/mod.rs:498`)              |

If the project later moves to the git rev, expect to rename `FairMutex` to `TerminalLock` and re-run
the `term-*` scenarios. Do not mix versions across apps.

## Rio-VT API (0.5.32)

Everything below was compiled and run in `/tmp/tvt2` unless marked "read only".

**Crates.** Depend on `rio-vt` only. `teletypewriter` and `corcovado` come through its re-exports
(`rio_vt::teletypewriter`, `rio_vt::corcovado`), so no second dependency is needed.

**Spawn a PTY.** `teletypewriter::create_pty_with_spawn(shell: Option<&str>, args: Vec<String>,
cwd: &Option<String>, env: Option<Vec<(String, String)>>, cols, rows, px_w, px_h) -> Result<Pty>`
(`vendor/rio/teletypewriter/src/unix/mod.rs:526`; same shape in 0.5.32).

- `shell: None` starts the user's login shell; on macOS it is wrapped in `/usr/bin/login` (doc
  comment, `unix/mod.rs:510-513`). A named program runs exactly as given, with no `login`.
- A command is `Some("/bin/cat")` plus `args`. Used for `term-flood` and the echo loop.
- `env` is applied over the inherited environment. A GUI app has no useful `TERM`, so set
  `TERM=xterm-256color` and `COLORTERM=truecolor`, as librio does
  (`vendor/rio/librio/src/lib.rs:826-846`).
- Windows has a different function, `create_pty` (`teletypewriter/src/windows/mod.rs:52`); read
  only.

**Terminal state.** `Crosswords::new(CrosswordsSize::new(cols, rows), CursorShape::Block, listener,
WindowId::from(id), route_id, scrollback_lines)`. Wrap it in `Arc<FairMutex<Crosswords<L>>>`.

**Feed output.** Two options:

1. `performer::Machine::new(term_arc, pty, listener, WindowId, route_id)`, then `machine.channel()`
   (a `Sender<Msg>`) and `machine.spawn()`. The reader thread reads the PTY, parses, and updates
   the grid. Chosen for the apps. Tested.
2. Headless: `Processor::default().advance(&mut term, bytes)` with `pty.reader().read(..)` on your
   own thread (`/tmp/tvt`). Tested; useful for tests with no PTY.

**Read the grid.** All under the lock.

| Need               | API (0.5.32)                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Rows and columns   | `term.columns()`, `term.screen_lines()` (`rio-vt-0.5.32/src/crosswords/mod.rs`)                                                                                                                                                                                                                                                                                                  |
| Cells              | `term.visible_rows() -> Vec<Row<Square>>`, then `rows[y][Column(x)]` (`mod.rs:2263`)                                                                                                                                                                                                                                                                                             |
| Character          | `Square::c()`. Empty cells are `'\0'`; map to a space when drawing                                                                                                                                                                                                                                                                                                               |
| Wide characters    | `sq.wide()` is `Wide::Narrow`, `Wide::Wide`, or `Wide::Spacer`. `日` was `Wide`, the next cell `Spacer`                                                                                                                                                                                                                                                                          |
| Colors, attributes | `term.grid.style_of(&sq) -> Style { fg, bg, underline_color, flags }` (`grid/mod.rs:695`). `fg`/`bg` are `AnsiColor::{Named, Indexed(u8), Spec(ColorRgb)}`; `flags` is `StyleFlags` (BOLD, ITALIC, DIM, INVERSE, HIDDEN, STRIKEOUT, five underline kinds, blink) (`vendor/rio/rio-vt/src/crosswords/style.rs:25-46`). True color `38;2;255;100;0` came back as `Spec(255,100,0)` |
| Palette            | `term.colors()` (`mod.rs:789`) for OSC-set colors; resolve `Named`/`Indexed` against your theme                                                                                                                                                                                                                                                                                  |
| Cursor             | `term.cursor() -> CursorState { pos, content: CursorShape }` (`pos.rs:54`). Shape is `Hidden` when scrolled back or DECTCEM off                                                                                                                                                                                                                                                  |
| Modes              | `term.mode()` with `Mode::{APP_CURSOR, BRACKETED_PASTE, ALT_SCREEN, MOUSE_*}` (`vendor/rio/rio-vt/src/crosswords/mod.rs:80-113`)                                                                                                                                                                                                                                                 |
| Scrollback         | `term.history_size()`, `term.display_offset()`, `term.scroll_display(Scroll::{Delta(i32), PageUp, PageDown, Top, Bottom})`                                                                                                                                                                                                                                                       |

**Dirty rows.** Two levels:

- `term.peek_damage_event() -> Option<TerminalDamage>` (`Full`, `Partial`, `Noop`) says whether to
  draw at all. `term.reset_damage()` consumes it.
- `term.snapshot_visible(&damage, &mut rows, &mut row_styles, &mut extras)` copies only the changed
  rows and sets `Row::dirty` on them (`mod.rs:2269`, `grid/row.rs:62`). Tested: after a full
  snapshot and a reset, typing into `cat` marked rows `[1, 2]` dirty and nothing else.
- The reader raises `RioEvent::TerminalDamaged` once, then sets `damage_event_in_flight = true`.
  **The UI must set `term.damage_event_in_flight = false` when it consumes damage, or no further
  wake-ups arrive** (`rio-vt-0.5.32/src/performer/mod.rs:249-256`; librio does the same at
  `render_state.rs:298,317`).

**Resize and reflow.** Call both, in this order (`vendor/rio/librio/src/lib.rs:1211-1232`):
`term.lock().resize(CrosswordsSize::new(cols, rows))` and
`tx.send(Msg::Resize(WindowSize { rows, cols, width: px_w, height: px_h }))`. The first reflows the
grid, the second sets the PTY winsize (SIGWINCH). A 40x10 resize took 8 to 30 microseconds on an
80x24 grid with little content. The `term-resize` scenario with 10,000 wrapped lines has not been
measured.

**Selection.** `term.selection = Some(Selection::new(SelectionType::Simple | Block | Lines |
Semantic, Pos::new(Line(r), Column(c)), Side::Left))`, then `sel.update(pos, Side::Right)`, and
`term.selection_to_string() -> Option<String>` for copy (`rio-vt-0.5.32/src/crosswords/mod.rs:2569`;
README example `vendor/rio/rio-vt/README.md`). To paint the highlight, ask
`selection.to_range(&term)` for a `SelectionRange` and test cells with `contains`
(`selection.rs:60,284`). Read only for the painting part.

**Keys, mouse, paste.** Not in the published crate (see "Gotchas"). Send bytes with
`tx.send(Msg::Input(Cow::Owned(bytes)))`. HEAD has `rio_vt::paste::encode`
(`vendor/rio/rio-vt/src/paste.rs:105`); 0.5.32 does not (`ls rio-vt-0.5.32/src` shows no
`paste.rs`).

**Events.** Implement `EventListener::send_event(&self, RioEvent, WindowId)` (`event/mod.rs:498`).
Useful variants: `TerminalDamaged(route)`, `Render`, `Title(route, String)`, `ChildExited(route,
Option<i32>)`, `CloseTerminal(route)`, `PtyWrite`. The listener runs on the reader thread, so it
must only set a flag or send on a channel.

## Standalone build proof

Throwaway crates in `/tmp/tvt`, `/tmp/tvt2`, `/tmp/tvt3` (outside the repo; nothing under `apps/`
or `scripts/` was touched).

```toml
[dependencies]
rio-vt = "=0.5.32"
```

| Check                                                             | Result                                                                                                                    |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Toolchain                                                         | rustc 1.100.1 (20ddd0171 2026-11-25), macOS arm64                                                                         |
| Clean `cargo build --release`                                     | 26.4 s wall (50.5 s user), dependencies included                                                                          |
| Crates (`cargo tree --prefix none -e normal \| sort -u \| wc -l`) | 58, including the throwaway crate itself                                                                                  |
| Binary (default release profile, not stripped)                    | 1.5 MB                                                                                                                    |
| `/bin/echo hello` through the PTY                                 | first row `hello`, followed by `'\0'` in empty cells (`/tmp/tvt/src/main.rs`)                                             |
| `Machine` reader thread, `/bin/sh -c printf ...; cat`             | colors, bold+underline, wide `日本語`, partial damage, typed input, resize, shutdown all worked (`/tmp/tvt2/src/main.rs`) |
| Parser only, 10 MiB of SGR lines, 120x40, 10k scrollback          | 33 ms (indicative, not a benchmark: single run, no PTY, no rendering)                                                     |

The `term-10mb.txt` fixture does not exist yet (`results/tmp/files/` has no such file), so the
10 MiB number used a synthetic buffer.

Two bugs of mine worth knowing, both in "Gotchas": a self-deadlock from two `term.lock()` calls in
one `println!`, and the missing `damage_event_in_flight` reset.

## Recommended dependency block

```toml
[dependencies]
rio-vt = "=0.5.32"
```

No features. The default is `pty`; `clipboard`, `graphics`, `renderer`, `wgpu`, `x11`, `wayland`,
and `rio-window` stay off (`rio-vt-0.5.32/Cargo.toml`, `[features]`). Use each app's own clipboard
path for copy and paste.

`snapshot_visible` takes a `rustc_hash::FxHashMap<u16, Extras>`. An app that stores that buffer in a
struct needs `rustc-hash = "=2.1.3"` (the version `rio-vt` resolved in `/tmp/tvt`); an app that
keeps the buffers as locals can write `Default::default()` and add nothing.

If Rio-VT cannot build for a framework, the fallback is libghostty-vt (Zig, C API, no PTY) plus
`portable-pty`. Not evaluated.

## Integration sketch

The sketch below does not compile as written against 0.5.32: `Machine::new` returns a different
error type, and there is no `Wide::LeadingSpacer` variant (found by the gpui agent in batch C).
Treat it as an outline; `apps/gpui-bench/src/term.rs` is a working version.

Same shape in every app. Only the wake-up call differs per framework.

```rust
use rio_vt::ansi::CursorShape;
use rio_vt::crosswords::pos::Column;
use rio_vt::crosswords::{Crosswords, CrosswordsSize};
use rio_vt::event::sync::FairMutex;
use rio_vt::event::{EventListener, Msg, RioEvent, TerminalDamage, WindowId, WindowSize};
use rio_vt::performer::Machine;
use rio_vt::teletypewriter::create_pty_with_spawn;
use std::{borrow::Cow, sync::{atomic::{AtomicBool, Ordering}, Arc}};

#[derive(Clone)]
struct Wake(Arc<AtomicBool>, /* framework wake handle */);
impl EventListener for Wake {
    // Runs on the reader thread: set a flag, poke the UI, nothing else.
    fn send_event(&self, e: RioEvent, _: WindowId) {
        if matches!(e, RioEvent::TerminalDamaged(_) | RioEvent::Render) {
            self.0.store(true, Ordering::Release); /* + wake the UI loop */
        }
    }
}

pub struct Cell { pub ch: char, pub fg: AnsiColor, pub bg: AnsiColor, pub flags: StyleFlags, pub wide: Wide }

pub struct Term {
    term: Arc<FairMutex<Crosswords<Wake>>>,
    tx: rio_vt::corcovado::channel::Sender<Msg>,
    rows: Vec<Row<Square>>, styles: Vec<Vec<Style>>,
    extras: rustc_hash::FxHashMap<u16, rio_vt::crosswords::square::Extras>, // snapshot buffers
    _io: std::thread::JoinHandle<(Machine<Pty, Wake>, rio_vt::performer::State)>,
}

impl Term {
    pub fn spawn(cmd: Option<(&str, Vec<String>)>, cols: u16, rows: u16, scrollback: usize, wake: Wake) -> std::io::Result<Self> {
        let size = CrosswordsSize::new(cols as usize, rows as usize);
        let term = Arc::new(FairMutex::new(Crosswords::new(size, CursorShape::Block, wake.clone(), WindowId::from(1), 1, scrollback)));
        let (shell, args) = cmd.map_or((None, vec![]), |(s, a)| (Some(s), a));
        let env = vec![("TERM".into(), "xterm-256color".into()), ("COLORTERM".into(), "truecolor".into())];
        let pty = create_pty_with_spawn(shell, args, &None, Some(env), cols, rows, 0, 0)?;
        let machine = Machine::new(term.clone(), pty, wake, WindowId::from(1), 1).map_err(std::io::Error::other)?;
        let tx = machine.channel();
        Ok(Self { term, tx, rows: vec![], styles: vec![], extras: Default::default(), _io: machine.spawn() })
    }

    pub fn write(&self, bytes: Vec<u8>) { let _ = self.tx.send(Msg::Input(Cow::Owned(bytes))); }

    pub fn resize(&self, cols: u16, rows: u16, px_w: u16, px_h: u16) {
        self.term.lock().resize(CrosswordsSize::new(cols as usize, rows as usize));
        let _ = self.tx.send(Msg::Resize(WindowSize { rows, cols, width: px_w, height: px_h }));
    }

    /// Indices of rows to repaint. Call once per frame; empty means draw nothing.
    pub fn dirty_rows(&mut self) -> Vec<usize> {
        let mut t = self.term.lock();
        let damage = if self.rows.is_empty() { TerminalDamage::Full } else { t.peek_damage_event().unwrap_or_default() };
        t.reset_damage();
        t.damage_event_in_flight = false; // without this the reader never wakes the UI again
        t.snapshot_visible(&damage, &mut self.rows, &mut self.styles, &mut self.extras);
        let out = (0..self.rows.len()).filter(|&i| self.rows[i].dirty).collect();
        for r in &mut self.rows { r.dirty = false; }
        out
    }
    // cell(y, x): ch = rows[y][Column(x)].c() ('\0' -> ' '), wide = .wide(), style = styles[y][x];
    // bg-only cells (erase fills) carry the color in the cell: use grid.style_of(&sq) for those,
    // as librio's RenderState::style_at does (vendor/rio/librio/src/render_state.rs:531).
}
impl Drop for Term { fn drop(&mut self) { let _ = self.tx.send(Msg::Shutdown); } }
```

`dirty_rows` through `snapshot_visible` was run (rows `[1, 2]` dirty after typing); the struct as a
whole was not compiled as one unit. The `/tmp/tvt2` program has the tested calls.

Data flow in each app:

```mermaid
flowchart LR
  shell["Shell or command"] <--> pty["PTY<br/>(teletypewriter)"]
  pty --> reader["Reader thread<br/>(Machine)"]
  reader --> term["Terminal state<br/>grid, scrollback, selection"]
  term -->|"damage event"| ui["UI thread<br/>draws dirty rows only"]
  ui -->|"keys and mouse<br/>(shared encoder)"| pty
```

## Gotchas

**Threading.**

- `Crosswords` is behind a non-reentrant `parking_lot` mutex. Two `term.lock()` calls in one
  expression deadlock (`println!("{} {}", term.lock().columns(), term.lock().screen_lines())` hung
  my test). Take the lock once, copy out, drop it, then draw.
- Hold the lock only to copy rows. Parsing blocks on the same lock; a long draw under the lock
  stalls output.
- The listener callback runs on the reader thread. It must not lock the terminal or touch UI state.
- `damage_event_in_flight` must be cleared by the consumer (see "Dirty rows").
- After `Msg::Shutdown`, the reader ends without sending `ChildExited` (`performer/mod.rs`,
  `ExitReason::Shutdown` arm). Child exit by itself does send `ChildExited` then `CloseTerminal`.
  Not tested for a short-lived child; the doc comment in `vendor/rio/rio-vt/README.md` describes it.
- macOS: the reader raises its QoS (`raise_io_thread_priority`,
  `vendor/rio/rio-vt/src/performer/mod.rs:76`); do not move it to another thread.

**Keys, mouse, paste.** Write the encoder once per app, to this shared behavior:

- Printable text: send the UTF-8 bytes as typed (including IME commits).
- Enter `\r`, Tab `\t`, Backspace `0x7f`, Escape `0x1b`, Ctrl+letter `0x01..0x1a`.
- Arrows `ESC [ A..D`, or `ESC O A..D` when `Mode::APP_CURSOR` is set;
  Home/End/PageUp/PageDown/Delete as xterm; Alt as an ESC prefix.
- Mouse: only when a `Mode::MOUSE_*` bit is set; SGR form `ESC [ < b ; x ; y M|m` (1-based), the
  logic in `vendor/rio/librio/src/lib.rs:780-815`. Otherwise the mouse selects text.
- Paste: with `Mode::BRACKETED_PASTE`, send `ESC [ 200 ~`, the text with ESC bytes removed, then
  `ESC [ 201 ~`; otherwise send the text with `\n` turned into `\r`. (HEAD's `paste::encode` does
  this; 0.5.32 has no equivalent.)
- The kitty keyboard protocol and `modifyOtherKeys` are in librio's `key.rs`; skip them in the
  bench. All three apps skip them equally.

**Wide characters and graphemes.** Cells hold one `char`. A wide character occupies a `Wide` cell
and a `Spacer` cell; draw the glyph across both and skip the spacer. Emoji ZWJ sequences and
combining marks live in per-cell extras (`Square::has_grapheme`, `extras` map in the snapshot); a
plain `c()` read shows only the first scalar. Mode 2027 grapheme clustering uses `rio-unicode`
(comment in `vendor/rio/rio-vt/Cargo.toml`). Whether each framework's text shaper can render the
cluster is a separate question for the apps.

**True color and palette.** True color is stored as `Spec(r,g,b)`. `Named` (foreground, background,
the 16 ANSI colors) and `Indexed(0..255)` need the app's palette; take it from the theme, with
`term.colors()` overrides from OSC 4/10/11. `StyleFlags::INVERSE` swaps fg and bg; `DIM`, `HIDDEN`,
and `BOLD` are flags, not colors.

**Empty cells.** `Square::c()` returns `'\0'` for blank cells. Map it to a space before shaping.

**Fonts.** The grid is monospace, one cell width per column. Measure the Obel Mono advance at 13 px
once and derive cols and rows from the view size. Draw runs of equal style per row, not per cell.

**Docs lag the code.** The README and website describe HEAD (0.6.0). Check names against
`rio-vt-0.5.32/src/` before writing code: `FairMutex` versus `TerminalLock`, no `Msg::Reply`.

**Licensing.** `rio-vt` and `teletypewriter` are MIT. Dependency tree on aarch64-apple-darwin
(`cargo metadata`, `/tmp/tvt`): 33 `MIT OR Apache-2.0`, 12 `MIT`, plus single crates under
`Unlicense OR MIT`, `Zlib` (`zlib-rs` 0.6.9), `0BSD OR MIT OR Apache-2.0` (`adler2`), and one
**MPL-2.0**: `option-ext` 0.2.0, pulled in by `dirs` via `teletypewriter`. MPL-2.0 is file-level
copyleft and allows closed-source use if the crate is unmodified; record it in the license check
(`scripts/bench-audit.sh`).

**Platform.** macOS and Linux use the Unix PTY. Windows uses ConPTY through a different function
(`create_pty`); the bench is macOS-only for the terminal, so this is read only.

## Maturity (Rio-VT)

- Repo `raphamorim/rio`: MIT, 7,794 stars, created 2022-10-05, last push 2026-12-01 (`gh api
  repos/raphamorim/rio`). `rio-vt` first published 2026-07-26 (crates.io `created_at`), 30
  versions, about 250,000 downloads. Releases `v0.5.30` to `v0.5.32` between 2026-11-12 and
  2026-11-15 (`gh api repos/raphamorim/rio/releases`).
- Contributors: `raphamorim` 4,354 commits; the next human contributor has 17 (`gh api
  repos/raphamorim/rio/contributors`, all time). Effectively a single maintainer. 514 commits since
  2026-06-04 (commits API page count).
- `rio-vt` is young as a standalone crate (announced 2026-07-27 per the librio page) but the engine
  has shipped inside the Rio terminal since 2022. Expect API churn between 0.5.x and 0.6.
- Tests: `vendor/rio/rio-vt/src/performer/tests.rs` (2,085 lines), benches `vt_input`, `vt_frame`.

## Chart drawing APIs

The Charts window (phase 2 item 18) draws with each framework's own API: 4 lines of 10,000 points
streaming at 60 points/s per series, a bar chart, a 100,000-point scatter plot with hover and
pan/zoom, and a sparkline column. Pins: `rune` `7b09698beec3f15107d7970187dd22cbfc801b01`, `cpui`
`f4a1586cfb76d04543f7b0e1c56543852edfc572` (version 0.1.3 per README), `gpui` crate `=0.2.2`.

| Capability             | Rune                                | CPUI                                         | GPUI 0.2.2                        |
| ---------------------- | ----------------------------------- | -------------------------------------------- | --------------------------------- |
| Custom drawing element | `canvas_with`, `Shape`              | `ui.canvas`, `ui.custom_area` + `App::paint` | `canvas(prepaint, paint)`         |
| Polyline               | `Shape::stroke` (round joints)      | `Stroke::Line` per segment                   | `PathBuilder::stroke` + `line_to` |
| Filled polygon         | any simple polygon, paths           | convex only                                  | `PathBuilder::fill`, any path     |
| Curves and arcs        | quad and cubic Bezier, SVG path     | circles and arcs                             | quad, cubic, arc                  |
| Rectangles             | `Shape::rect`, `rounded_rect`       | `rect`, `rounded`                            | `paint_quad` (radius, border)     |
| Gradient               | yes, on shapes and boxes            | none found                                   | linear only, on quads and paths   |
| Clip                   | element clips; hard clip unverified | `Frame::within(rect)`                        | `with_content_mask`               |
| Text in the drawing    | element text, `text()`              | `Painter::text`, `Frame::text`               | `ShapedLine::paint`               |
| Hit testing and hover  | `on_hover`, `on_pointer_move_local` | `ui.pointer()`, `Response::hovered`          | `insert_hitbox`, `on_mouse_event` |
| Wheel / scroll         | `on_wheel`                          | `Input::scroll`, `scroll_x`                  | `ScrollWheelEvent`                |
| Pinch (trackpad)       | `on_magnify`                        | none found                                   | none found                        |
| Chart widget shipped   | yes, `rune-kit` line and bar        | no                                           | no                                |

### Rune

- Drawing element: `canvas(shape)` and `canvas_with(|size, scale| Shape)` at
  `vendor/rune/crates/rune/src/el.rs:535,543`. `canvas_with` rebuilds the shape from the laid-out
  size on every paint (`el/visuals/paint.rs:329`), so it can follow a streaming series.
- `Shape` is a command list (`vendor/rune/crates/rune-core/src/shape.rs:127`): `stroke` polyline
  with round caps and joints (`:142`), `stroke_with` (closed, cap) (`:147`), `fill` polygon
  (`:174`), `triangles` (`:199`), `rect` and `rounded_rect` (`:222,227`), `stroke_path`,
  `fill_path`, `fill_path_with` (nonzero or even-odd) (`:242-272`), SVG path strings (`:316-346`),
  and `trimmed`/ `drawn` for path animation (`:388,397`). `Path` has `move_to`, `line_to`,
  `quad_to`, `cubic_to`, `polygon`, `close` (`:591-660`).
- Gradients: `Shape::fill_gradient`, `fill_path_gradient`, `rect_gradient`
  (`rune-core/src/shape/gradient.rs:267-324`) with `Gradient::linear`, `linear_angle`, `radial`
  (`:89-110`); box gradients `El::linear_gradient`, `radial_gradient`, `conic_gradient`
  (`rune/src/el/visuals/paint.rs:222-285`).
- Clipping: `clip_rounded`, `clip_corners`, `clip_soft` clip an element's children
  (`paint.rs:486-514`). Whether a `Shape` is hard-clipped to its own box is unverified.
- Input: `on_wheel` (two-finger scroll pans), `on_magnify` (pinch zoom about the pointer),
  `on_rotate` and drag with `Live` camera values that move the world without a relayout
  (`rune/examples/canvas_input.rs`, header comment; `rune/src/input/canvas_input.rs:23,83,239,299`).
  Hover: `on_hover`, `on_pointer_move_local` (`rune/src/el/layout/pointer.rs:133-193`).
- Ships charts: `LineChart` and `BarChart` in `vendor/rune/crates/rune-kit/src/chart/` (module doc,
  `mod.rs:1-8`), hover guide and readout, themed through kit tokens. The bench draws with `Shape`
  instead, to measure the framework; `LineChart` takes `Vec<f32>` per series and rebuilds the
  element, which is the reference for "whole-tree rebuild" cost.
- Limits per frame (maximum vertices or ops): unverified.

### CPUI

- Two ways to draw. `ui.canvas(w, h).paint(|p| ...)` records commands into a `Painter`
  (`vendor/cpui/crates/cpui/src/ui/canvas.rs:33,553`). `ui.custom_area(tag, w, h)` is painted by
  `App::paint(tag, &mut Frame, rect)` with the full `cpui_render::Frame`
  (`canvas.rs:130`; `crates/cpui/src/app.rs:60`). `.revision(n)` redraws only when `n` changes
  (`canvas.rs:207`); without it the area redraws every frame.
- `Painter` has `rect`, `rounded`, `line`, `circle`, `icon`, `text`, `measure`
  (`crates/cpui/src/ui/painter.rs:194-326`). No polygon or path.
- `Frame` has `rect`, `rounded`, `rect_corners`, `stroke(&[Stroke], width, color, clip)` with
  `Stroke::Line`, `Circle`, `Arc` (round ends) (`crates/cpui-render/src/draw/frame.rs:570`,
  `draw/canvas.rs:315-325`), `polygon(&[(f32, f32)], color, clip)` for **convex** polygons with
  antialiased edges (`frame.rs:601`), `shadow` (`:634`), `pixels` / `pixels_scaled` to blit an RGBA
  buffer (`:249,281`), and `within(clip, ..)` for clipping (`:167`).
- A polyline is a list of `Stroke::Line` segments, one per pair of points. A filled area under a
  line must be split into convex pieces. Only icon-sized stroke sets are cached as coverage masks
  (`frame.rs` doc on `stroke`), so a 10,000-point series is rasterized on the CPU each time it
  redraws. A scatter of 100,000 points is `Stroke::Circle` or tiny `rect` calls, or one `pixels`
  blit of a buffer the app rasterizes itself.
- Gradients: none found (`grep -ri gradient` over `vendor/cpui/crates` matched nothing).
- Input: `Input { pointer, pressed, down, scroll, scroll_x, shift, command, .. }`
  (`crates/cpui/src/input.rs:598-640`), read through `ui.input()` (`ui.rs:1328`) and
  `ui.pointer()` (`ui.rs:513`). No pinch or magnify field (`grep -rn pinch` found nothing). Pan is
  derived from `down` and pointer movement; zoom from `scroll` with a modifier.
- Hover and hit testing: `Response::hovered()` (`ui/widget.rs:125`) on the canvas as a whole;
  per-point hit testing is the app's own math on `pointer`.
- No chart widget in `crates/cpui/src/ui/`.

### GPUI 0.2.2

- Element: `canvas(prepaint, paint)` returns a `Canvas` element with a `Style`
  (`gpui-0.2.2/src/elements/canvas.rs:10`). The paint closure gets `Bounds<Pixels>`, `&mut Window`,
  `&mut App`.
- Paint calls on `Window`: `paint_quad(PaintQuad)` with corner radii, borders, and a `Background`
  (`window.rs:2839`; `fill`, `outline` at `:5078,5090`), `paint_path(Path<Pixels>, color)`
  (`window.rs:2860`), `paint_shadows` (`:2806`), `paint_underline` (`:2877`), `paint_svg` (`:3065`),
  `paint_image` (`:3129`), `paint_layer` (`:2782`), `with_content_mask` for clipping (`:2384`), and
  `ShapedLine::paint` for text (`text_system/line.rs:128`).
- Paths: `PathBuilder::stroke(width)` or `::fill()` (`path_builder.rs:88,96`), `.dash_array`
  (`:108`), `move_to`, `line_to`, `curve_to`, `cubic_bezier_to`, `arc_to`, `add_polygon`, `close`
  (`:125-199`), then `.build() -> Result<Path<Pixels>>` (`:244`). Tessellation is done by `lyon` on
  the CPU each time a path is built.
- Index type: both tessellators use `VertexBuffers<Point, u16>` (`path_builder.rs:262,308`), so one
  built path is limited to 65,535 vertices. A stroked series of 10,000 points is likely near that
  limit (about 4 vertices per segment): split a series into several paths. Not tested at runtime.
- Gradients: `linear_gradient(angle, from, to)` with two stops only (`color.rs:765`), and
  `pattern_slash` (`:737`). `paint_quad` and `paint_path` accept a `Background`.
- Clipping: `with_content_mask` (`window.rs:2384`). `div().overflow_hidden()` clips children;
  not read.
- Input: `ScrollWheelEvent` with `ScrollDelta::Pixels | Lines` (`interactive.rs:363,395`),
  `Window::insert_hitbox` and `on_mouse_event` (`window.rs:3305,3421`), `div().on_mouse_move`,
  `on_hover`, `on_scroll_wheel` (`elements/div.rs:263,525,312`), `Window::mouse_position`
  (`window.rs:1893`). **No pinch or magnify event** (a case-insensitive grep for `pinch` and
  `magnif` over `gpui-0.2.2/src` returned nothing).
- Redraw: `Window::request_animation_frame` (`window.rs:1654`) re-notifies the current view next
  frame; an idle view draws nothing.
- No chart widget. GPUI ships primitives only (`docs/research/gpui.md:251`).

## Open questions

1. Decided on 2026-12-30: 0.6.0 from crates.io. The question was: 0.5.32 on crates.io (recommended)
   or the unreleased git HEAD with the newer `TerminalLock` and split reader/writer threads. HEAD
   may be faster under flood; the cost is a git rev dependency and a larger lockfile. Needs a
   decision before the apps start.
2. The key, mouse, and paste encoders are not in `rio-vt` 0.5.32. Three apps will each write the
   same ~100 lines. A copied identical file in each app keeps the comparison fair; a shared crate
   would break the "no shared workspace" rule.
3. `term-flood` needs `results/tmp/files/term-10mb.txt`, which does not exist yet.
4. Whether a `Shape` is hard-clipped to its element box in Rune, and the per-frame vertex limits in
   Rune and CPUI, are unverified.
5. How each framework wakes its UI from the reader thread (a channel into the framework's
   executor, a `Tx` handle, or a timer poll) is for the app agents to decide; none is verified here.
