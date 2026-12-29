# Developer experience scores

Scores from 1 to 5 for the 13 aspects in docs/criteria.md section D, one reviewer for all three
frameworks, 2026-12-05. Frameworks: Rune (git `7b09698`), CPUI (git `f4a1586`), GPUI (crates.io
`0.2.2`). GPUI Fast, added on 2026-12-07, is not scored yet; its friction log is in
[`research/gpui-fast.md`](research/gpui-fast.md) under "DX notes".

The scores belong to those pins. On 2026-12-30 the apps moved to Rune `7db41ec`, CPUI `0.4.3` and
GPUI `0.3.0`, and nothing here was scored again. The aspect most affected is upgrade cost, which now
has a real upgrade behind it: see the note in [that section](#upgrade-cost).

## Method

The reviewer built nothing and ran nothing. Every score comes from the evidence already in the
repo: the "DX notes" friction logs in [`research/rune.md`](research/rune.md),
[`research/cpui.md`](research/cpui.md) and [`research/gpui.md`](research/gpui.md),
[`KNOWN_ISSUES.md`](../KNOWN_ISSUES.md), [`LEDGER.md`](LEDGER.md), the reports in
[`reports/`](reports/), and `git log` of `apps/<key>-bench`.

Scale, the same for every framework and aspect:

| Score | Meaning                                                |
| ----- | ------------------------------------------------------ |
| 5     | Nothing to work around; the evidence shows no friction |
| 4     | Minor friction, fixed in minutes                       |
| 3     | Works, with recorded workarounds or hours lost         |
| 2     | Frequent workarounds, or a blocking gap in one area    |
| 1     | Unusable for the bench app                             |

Limits that apply to every score:

- Three different agents wrote the three logs, and each counted differently. Rune's log says
  "0 invented APIs" in most batches because its author read the source before writing calls;
  CPUI's log lists each wrong guess. Counts are compared with that in mind, and a lower count
  does not win on its own.
- The numbers the proxies need from phase 5 (`bench-iterate`, `bench-test`) do not exist yet.
  Where a proxy is missing, the score says so and rests on the log.
- "Lines of app code" counts `.rs` files under `apps/<key>-bench/src`, including `term_input.rs`
  (823 lines, shared and identical in all three). The "without tests" figure removes `tests.rs`
  and `term_input.rs`.

## Summary

| Aspect           | Rune | CPUI | GPUI |
| ---------------- | ---- | ---- | ---- |
| API ergonomics   | 4    | 4    | 3    |
| Documentation    | 3    | 4    | 2    |
| Learning curve   | 4    | 4    | 3    |
| Compiler errors  | 4    | 3    | 3    |
| Iteration speed  | 2    | 4    | 2    |
| Debugging        | 3    | 2    | 2    |
| Async and state  | 3    | 3    | 4    |
| Stability        | 3    | 3    | 4    |
| Ecosystem        | 4    | 3    | 2    |
| AI-assistant fit | 4    | 3    | 2    |
| Runtime errors   | 3    | 2    | 3    |
| Architecture fit | 3    | 4    | 3    |
| Upgrade cost     | 2    | 2    | 3    |
| **Mean**         | 3.23 | 3.15 | 2.77 |

```mermaid
xychart-beta
  title "Mean DX score (1 to 5, higher is better)"
  x-axis [Rune, CPUI, GPUI]
  y-axis "score" 0 --> 5
  bar [3.23, 3.15, 2.77]
```

Rune and CPUI are 0.08 apart, which is inside the noise of a single reviewer working from logs.
Read the result as "GPUI trails by about 0.4 to 0.5, Rune and CPUI tie". The per-aspect scores
carry more information than the mean: CPUI wins iteration speed and documentation, Rune wins
ecosystem and AI-assistant fit, GPUI wins async and stability.

## API ergonomics

Proxy, lines of app code: Rune 18,065 (15,385 without tests), CPUI 23,464 (20,319), GPUI 22,855
(20,689), all with the same 38 items built.

- **Rune, 4.** `view: fn(&S, &mut Cx<S>) -> El` with handlers on `&mut S` "maps well onto the app";
  `rune-kit` supplied `Table`, `TextArea`, `CodeEditor`, `Markdown`, `ScrollBar` and `Switch`, so
  the app is the shortest. Costs: `view`, `poll` and `setup` are `fn` pointers, so everything lives
  in `S`, and "a view cannot write state" forced a `Cell` for the system appearance.
- **CPUI, 4.** `ui.table` gave sorting headers, resizing, selection and keyboard navigation "in
  about 30 lines". Immediate mode needs row actions collected in locals because the row closure
  borrows `self.source` (friction log item 9), and nested closures capture `self` whole (item 21).
  The extra lines against Rune are mostly widgets CPUI lacks (`markdown.rs` 1,069 lines).
- **GPUI, 3.** Layout code is compact and the entity and context model is consistent, but many
  basic pieces are hand-built: the text input is 705 lines ("about 1 hour including the rework"),
  menu checkmarks and the context menu cost "about 150 lines of workaround code", and the router
  plus sidebar about 570 lines (KI-013, KI-066, KI-099, KI-101). The author's own score reads the
  same.

## Documentation

Proxy, things found only by reading source: Rune at least 10, CPUI about 7, GPUI about 25 (the
GPUI log counts "about 25 lookups").

- **Rune, 3.** The rustdoc is long and written for coding agents, and the module docs state what
  unbundled processes get. But the README drifts: `App::tray` "is in the README but does not
  exist". The widgets that carried the app were found by listing crates, not from the README:
  `Table` ("I found it by listing `vendor/rune/crates`"), `Sidebar`, `ImageCache`, `rune-notify`,
  `GridRow`, `grid_columns`. A hot reload feature that does not build at the pinned rev (KI-017)
  is also a documentation failure, since the README presents it.
- **CPUI, 4.** "The docs have a doctest on nearly every method", and they corrected most wrong
  guesses within one compile. Gaps: the wake handler that hot reload needs "is not in any cpui
  doc" (item 10), and how a canvas editor should order input and drawing (item 25). Three
  first-run test failures were learned from cpui's own tests (item 6).
- **GPUI, 2.** "GPUI has no docs site per version, and training data and `main` disagree with the
  published crate"; the research note itself claimed an activation-policy API that exists only on
  `main` (friction log, "Activation policy"). The README lists Xcode but not the separate Metal
  toolchain component (KI-003). Examples (`input`, `uniform_list`, `window`) were the real
  documentation.

## Learning curve

Proxy, minutes from the friction log: Rune about 11 min to the first window; CPUI and GPUI have no
stopwatch figure ("unverified").

- **Rune, 4.** About 11 min including a 5 min `cargo fetch` and a 2 min 15 s first release build;
  "almost every call I wrote from the docs compiled on the first try".
- **CPUI, 4.** Pinning took 5 min and "almost everything compiled on the first try"
  (`ui.row().children(..)`, `ui.button(..).clicked()`, `ui.list(n)`). No total minutes were
  recorded, so the score stops at 4.
- **GPUI, 3.** Window plus list plus button was "quick once the 0.2.2 examples were used", but the
  start cost was real: 2 min 56 s fetching the zed git repo for a plan that was dropped, a stale
  lockfile (`failed to select a version for core-foundation`, 1 min), the Metal toolchain error,
  and window-bound async updates "took the longest".

## Compiler errors

Proxy, worst message quoted.

- **Rune, 4.** Errors were mostly the author's: `u64: FromSql` not implemented, `E0382` on a moved
  `Arc`, `E0133` for `msg_send!` outside `unsafe`. `.p(...)` was "a compile error that named the
  fix". The one confusing error is a framework bug, not a user error: `error[E0308]: mismatched
  types` inside `rune` at `crates/rune/src/hot.rs:134` (KI-017).
- **CPUI, 3.** Worst: `cannot borrow *ui as mutable because it is also borrowed as immutable`
  caused by `ui.input().clone()` cloning the reference ("points at the right line but not at the
  cause", item 41). `error[E0599]: no associated function or constant named alloc found for struct
  UrlHandler` "does not mention the trait" (item 45). `objc2` selectors are unchecked: "a wrong
  `msg_send!` fails at run time".
- **GPUI, 3.** Traits outside the prelude make `no method named background_spawn found`, though
  "the compiler suggested the right trait import". Harder ones: `captured variable cannot escape
  FnMut closure body`, `implementation of MethodImplementation is not general enough`,
  `type gpui::window::DispatchEventResult is private` at a public function, and `Option<AnyElement>:
  IntoElement is not satisfied`. Each cost minutes, none cost hours.

## Iteration speed

Proxy, edit-to-screen: `scripts/bench-iterate.sh` has not run for any framework (phase 5), so the
scores use the hot reload attempts and the incremental release builds from the research notes.

- **Rune, 2.** Built-in hot reload (`hot` feature, `dx` plus `subsecond`) failed to build at the
  pinned rev (KI-017), after "about 25 min spent on installs, a scratch copy and two build
  attempts". Fallback `rune dev --mode restart`: 10.6 s from saving a label change to the first
  frame (one run). An incremental release build of the app crate takes 47 s to 2 min 5 s. A color
  change was not tried.
- **CPUI, 4.** Hot reload works on the bench app through `dx serve --hot-patch`: a title and red
  text color change took 1.06 s and was visible in a screenshot; adding a widget took 2.57 s with
  the same process id. Setup cost 35 s for `dx` plus one wake handler that no cpui doc mentions.
  Not tried: struct changes, state survival, platforms other than macOS. Incremental release
  build about 17 s. Four, not five, because state survival is unverified.
- **GPUI, 2.** `dx serve --hotpatch` fails at link time (`_IOSurfaceCreate`, then `_sqlite3_step`,
  KI-016); "no label or color change was patched into a running app". Without hot reload the
  baseline is a 27 s incremental release build (research note); the debug loop was not measured.

## Debugging

Proxy, tools available.

- **Rune, 3.** Debug builds print useful runtime diagnostics: `a focusable text field has no name a
  screen reader can say (give it El::label ...)` led to a real fix, and `first frame took 2866 ms
  (setup 2077 ms ...)` explained a Gatekeeper scan. `Runtime::accessibility_json` makes the tree
  inspectable and a `tooling` feature offers `--snap`, `--tree` and `--script` (not used, +3.5 MB).
  No layout overlay was tried, and a stripped release panic (`capacity overflow`) had no
  backtrace, which is the shared release profile rather than Rune.
- **CPUI, 2.** "`CPUI_TRACE=1` only. No inspector"; "no layout overlay or inspector (roadmap)".
  The 3 h segfault hunt (KI-001) had no tool that reached the AppKit stack.
- **GPUI, 2.** No inspector or overlay in 0.2.2 appears in any log (unverified for `main`).
  `debug_selector` and `debug_bounds` "are compiled out without `debug_assertions`", so release
  tests need hard-coded coordinates. The author timed paint closures by hand to find a 540 ms
  scatter (Charts row).

## Async and state

Proxy, workarounds needed.

- **Rune, 3.** `rune::Latest` and `task::spawn` make the SQLite pattern short, and results land
  through `poll`. Workarounds: a heartbeat (`wake_after(ZERO)`) so frame stats see `Drawn`;
  `AppHandle::update` never drains in headless runs (KI-021); a panicking task "tells nobody"
  (KI-100); a covered window is not drawn, which stalled scenarios (KI-074); `Runtime::invalidate`
  after direct state writes in tests. About six.
- **CPUI, 3.** Thread plus channel plus `Waker` is plain and worked, but "every `Waker::wake()`
  runs `update` and then redraws every window" (item 17), so the 10 fps tray animation costs 7% of
  a core; `update` sees the window list from before its own commands (item 15); the menu
  checkmark stays stale until `update` is woken again (item 23). About five.
- **GPUI, 4.** `background_spawn`, `spawn_in`, `observe` and `subscribe_in` form a built-in
  executor and a consistent update path; the author wrote that "foreground-only entities with
  explicit background tasks suit the channel pattern". Workarounds: a task field cancelled itself
  when its own update set it to `None` (the export silently never wrote), `cx.active_window()` is
  `None` while the app is inactive, and `on_next_frame` does not request a frame. About four.

## Stability

Proxy, crashes hit while building.

- **Rune, 3.** No crash is logged against Rune itself, but the `hot` feature does not compile at
  the pinned rev (KI-017), `idle` presents about 60 frames per second and costs 10 to 17% of a
  core (KI-133, open, cause not found; 13.1% in the quick benchmark), and the repo has no
  releases or tags: "Any rev can carry API changes" (`docs/research/rune.md`, Maturity).
- **CPUI, 3.** One segmentation fault in about 500 runs at exit, inside AppKit's frame view
  dealloc (KI-001, about 3 h, no root cause, worked around with `process::exit`). The log
  adds "no crash or panic in about 4,000 lines and a dozen full runs" before that, and that cpui
  "is five days old" with a `main` that has diverged from crates.io 0.1.3.
- **GPUI, 4.** No crash is logged. Published `0.2.2` is a fixed target. The instability is between
  `main` and `0.2.2` (about 20 call sites changed), which is counted under upgrade cost.

## Ecosystem

Proxy, widgets that had to be written by hand (counted from the ledger and KI entries, rough).

- **Rune, 4.** `rune-kit` ships the table, text area, code editor, Markdown, scroll bar, switch,
  sidebar rows, split view, and line and bar charts. By hand: the router, keymap and chords, the
  sidebar pane (KI-103), the terminal scroll bar (KI-126), the HTTP client and updater, the `wry`
  glue. About six. Gaps: no web view, `Markdown` parses on the UI thread (KI-111), `CodeEditor`
  colors only the first 128 KiB (KI-083) and is slow at 10,000 lines (KI-084).
- **CPUI, 3.** Ships `table`, `list`, `rich_text`, `alert`, `progress`, `sidebar_item`, file
  dialogs and notifications, but no Markdown (1,069-line `markdown.rs`, KI-094), no code editor
  (822 + 590 lines), no router, and about 400 lines of `objc2` and `tray-icon` for the tray,
  tray-only mode, Edit actions and About. About eight by hand. `Table` cannot stripe rows
  (KI-050).
- **GPUI, 2.** No text input beyond a single-line example, no multi-line editor (KI-066), table,
  Markdown (KI-099), scroll bar (KI-101), tooltip, context menu, or checkable menus (KI-013); no
  notifications, web view, single instance or Keychain (KI-088, KI-113, KI-116). About eleven by
  hand. Third-party component crates were not evaluated: unverified.

## AI-assistant fit

Proxy, invented or wrong APIs counted from the friction logs (rough, see the limits above).

- **Rune, 4.** Four invented names: `El::p`, `El::relative`, `Waker::wake` (a plain `Arc<dyn Fn>`),
  and the variant `NotAsked`; plus wrong assumptions such as `Tx::open_file` returning a path and
  `Tx` in a menu action targeting the focused window. Compiler errors named the fixes. The README
  documents a method that does not exist (`App::tray`), which misleads an agent that trusts it.
- **CPUI, 3.** About 15 wrong names, each corrected by a doctest or one compile: `Element<Text>
  ::small()`, `Color::luma`, `Key::Char`, `Ime::commit()`, `Response::dragged()`, `Waker::inert()`,
  `Input::ctrl`, `Color::to_rgba8`, `IconName::Images`, `theme.radius_md`, `scroll_to_row`, among
  others. A high count that the docs absorb.
- **GPUI, 2.** About 9 invented or wrong, and the cause is systematic: "GPUI has no docs site per
  version" and `main` differs from `0.2.2`: `Window::refresh_interval`, `inactive_frame_interval`,
  `WindowKind::Dialog`, `gpui_platform::application()`, `Rgba::opacity`, `try_global_mut`. The log
  rates it "poor on API recall, good on fixing from compiler errors".

## Runtime errors

Proxy, examples quoted.

- **Rune, 3.** Good: debug-build accessibility and slow-frame messages (see Debugging), and
  `fail()` now prints the reason to stderr. Bad: `Tx::minimize` "silently does nothing" for
  borderless windows, task panics are silent (KI-100), and a scenario stalled 16 to 20 s with no
  message while a window was covered (KI-074).
- **CPUI, 2.** Silent failures dominate: `Context::new` has an empty keymap so "key actions did
  nothing and gave no error" (item 6); opening a `.csv` "did nothing: no error, no stdout"
  (item 51); `objc2` selector mistakes only appear at run time; the exit crash (KI-001) had no
  message to follow.
- **GPUI, 3.** Some errors name the cause: `global hotkey Ctrl+Opt+Space not registered: HotKey
  already registered`, `No HttpClient available` (KI-015), `PathBuilder::build` errors above 65,535
  vertices. Others are silent: the self-cancelled dialog task "never wrote its file and no error
  appeared", `scroll_to` before first paint "was ignored", and the test platform panics with
  `not implemented` on `prompt_for_paths` (KI-082).

## Architecture fit

Proxy, lines of logic testable without the framework: a grep for files with no framework `use`
gives about 1,085 lines in 5 files for Rune, 2,868 in 9 for CPUI, and 1,837 in 8 for GPUI. The
grep is crude (Rune's `app.rs` state is plain data that imports Rune types), so it informs the
score without setting it. Test functions: Rune 152, CPUI 189, GPUI 94 (`#[test]` count).

- **Rune, 3.** One state `S` and handlers on `&mut S` suit tests, and the headless runtime ran the
  first 14 tests "first try". The cost: load, insert, HTTP and update flows could not run through
  the UI and moved "down to the `db` layer" (KI-021).
- **CPUI, 4.** State is "a plain struct", `cmd.rs` and `work.rs` hold the command channel, and
  `Context::accessibility()` made headless checks easy. One case was lost because `AppControl`
  cannot be built outside cpui, which forced `update_core`.
- **GPUI, 3.** Entities need a context, and the test platform has holes: `on_next_frame` never
  runs, `ExternalPaths` cannot be constructed (KI-077), `prompt_for_paths` is unimplemented
  (KI-082), `cx.active_window()` is `None` so `simulate_keystrokes("tab")` did nothing. Only 94
  tests, and 3 are ignored.

## Upgrade cost

Proxy, lines changed in an upgrade: no upgrade was performed in this project, so there is no
measured number. The only datapoint is GPUI's move from git `main` to `0.2.2`.

Note (2026-12-30, after scoring): the apps were upgraded once. Lines changed under `src/`, tests and
newly adopted APIs included: Rune +63 −45 (`e524170`), CPUI +78 −47 (`bbe0e9d`), GPUI 0.2.2 to 0.3.0
+595 −369 (`29b0f85`), GPUI Fast 0.1.22 to 0.1.25 +21 −17 (`d9657fa`). The scores below predate this
and need a new review.

- **Rune, 2.** No releases, no semver: "Pin a rev of `dev`". The build depends on a nine-line
  `[patch.crates-io]` block of Rune's forks. `dev` has moved on from the pin (`79d3e19`, 2026-12-04,
  not compiled). Upgrading is an unknown amount of work and `hot.rs` was already broken at the pin.
- **CPUI, 2.** The crate is days old and "0.x minors can break". The pinned `main` revision is not
  a descendant of the crates.io `v0.1.3` tag (26 commits ahead, 3 behind), `cpui-notify` is a
  second git dependency that must stay on the same rev, and adding it re-resolved three unrelated
  lockfile edges (item 34).
- **GPUI, 3.** About 20 call sites changed from `main` to `0.2.2` (`on_window_closed`,
  `track_scroll`, `EntityInputHandler`, and others), so a jump back to `main` is a known, bounded
  cost, and the published crate gives a stable pin. Three, not four, because `main` has dropped
  APIs the app uses and adds others (`gpui_platform`, AccessKit).

## What could not be scored well

- **Iteration speed.** No `bench-iterate` data; hot reload times are from single hand runs on
  CPUI and a 10.6 s restart on Rune.
- **Learning curve.** Minutes are recorded only for Rune.
- **Upgrade cost.** No upgrade performed; scores rest on release policy and one GPUI datapoint.
- **Debugging and runtime errors.** Rest on what the logs mention; none of the three was probed
  for inspectors or error quality on purpose. GPUI `main` tooling is unverified.
- **AI-assistant fit.** Counts depend on how carefully each author logged wrong guesses.
