//! The terminal scenarios: `term-flood` (10 MB of output through the PTY), `term-echo` (a key to
//! the echoed glyph on screen) and `term-resize` (a window resize with 10,000 lines of
//! scrollback), and the `terminal` screenshot state. They run a fixed command instead of a shell,
//! in the main window, so the frame fields come from the same heartbeat as every other scenario.

use std::time::{Duration, Instant};

use cpui::Ui;
use serde_json::{Map, Value, json};

use super::{SETTLE, fail, insert_percentiles, run_stage_age};
use crate::app::Bench;
use crate::cli::Scenario;
use crate::metrics::{self, ms};
use crate::term_input::encode_text;
use crate::terminal::SCROLLBACK;
use crate::terminal_ui::EchoProbe;
use crate::workload::{TERM_SHRINK, fill_program, flood_script};

const ECHO_KEYS: usize = 100;
const ECHO_PAUSE: Duration = Duration::from_millis(100);
/// A return after this many typed characters keeps the line from wrapping.
const ECHO_LINE: usize = 50;
/// The last line of `term-10mb.txt` starts with this number.
const FLOOD_MARKER: &str = "00250875";

impl Bench {
    fn terminal_failed(&self) {
        if let Some(error) = &self.terminal.error {
            fail(&format!("the terminal did not start: {error}"));
        }
    }

    fn terminal_ready(&self) -> bool {
        self.terminal.painted > 0 && self.terminal.term.is_some()
    }

    pub(super) fn terminal_scenario(
        &mut self,
        ui: &mut Ui<'_>,
        kind: Scenario,
        stage: u32,
        settled: bool,
        now: Instant,
    ) -> bool {
        match (kind, stage) {
            // The command runs once the terminal is shown, in the main window.
            (Scenario::TermEcho | Scenario::TermResize, 0) if settled => {
                self.terminal.command = Some(match kind {
                    Scenario::TermEcho => ("/bin/cat".to_string(), Vec::new()),
                    _ => ("/usr/bin/awk".to_string(), vec![fill_program(SCROLLBACK)]),
                });
                self.terminal.in_main = true;
                self.run().goto(1);
            }
            (Scenario::TermFlood, 0) if settled => {
                let Some(path) = self.files.fixture("term-10mb.txt") else {
                    fail("no terminal fixture: run scripts/file-fixtures.sh");
                };
                self.terminal.command = Some((
                    "/bin/sh".into(),
                    vec!["-c".into(), flood_script(&path.to_string_lossy())],
                ));
                self.terminal.marker = Some(FLOOD_MARKER.into());
                self.terminal.in_main = true;
                self.run().goto(1);
            }
            (Scenario::TermFlood, 1) => {
                self.terminal_failed();
                if self.terminal_ready() && run_stage_age(&self.scenario) >= SETTLE {
                    self.begin_window();
                    self.run().mark = Some(Instant::now());
                    if let Some(term) = &self.terminal.term {
                        term.write(b"\n".to_vec());
                    }
                    self.run().goto(2);
                }
            }

            // term-flood: from the start of `cat` to the child's exit (every byte parsed), and to
            // the first frame that shows the final screen.
            (Scenario::TermFlood, 2) => {
                self.terminal_failed();
                if let Some(visible) = self.terminal.final_visible
                    && let Some(exited) = self.terminal.term.as_ref().and_then(|t| t.exited_at())
                {
                    let start = self.run().mark.unwrap_or(now);
                    let size =
                        std::fs::metadata(self.files.fixture("term-10mb.txt").unwrap_or_default())
                            .map_or(0, |m| m.len());
                    let mut extra = Map::new();
                    extra.insert("bytes".into(), json!(size));
                    extra.insert("scrollback_lines".into(), json!(SCROLLBACK));
                    extra.insert(
                        "drain_done_ms".into(),
                        json!(ms(exited.saturating_duration_since(start))),
                    );
                    extra.insert(
                        "drain_visible_ms".into(),
                        json!(ms(visible.saturating_duration_since(start))),
                    );
                    let marker = self.terminal.final_marker_seen;
                    self.run().notes.push(format!(
                        "rio-vt reads the PTY and parses on its own thread; drain_done_ms ends \
                         when the engine reports the child's exit (all output parsed), \
                         drain_visible_ms at the frame drawn after the UI refreshed the \
                         grid for it; the last line of the file {} on screen",
                        if marker { "was" } else { "was NOT" }
                    ));
                    self.finish(Some(ui), extra);
                }
            }

            // term-echo: type into `cat` on the PTY; the kernel echoes each character.
            (Scenario::TermEcho, 1) => {
                self.terminal_failed();
                if self.terminal_ready() && run_stage_age(&self.scenario) >= SETTLE {
                    self.begin_window();
                    self.run().index = 0;
                    self.run().sent = 0;
                    self.run().goto(2);
                }
            }
            (Scenario::TermEcho, 2) => {
                let index = self.run().index;
                let Some(term) = self.terminal.term.as_ref() else {
                    return true;
                };
                let ch = (b'a' + (index % 26) as u8) as char;
                self.terminal.probe = Some(EchoProbe {
                    row: term.cursor.0,
                    col: term.cursor.1,
                    ch,
                    at: Instant::now(),
                    visible: None,
                });
                if let Some(term) = &self.terminal.term {
                    term.write(encode_text(&ch.to_string()));
                }
                self.run().goto(3);
            }
            (Scenario::TermEcho, 3) => {
                if let Some(probe) = &self.terminal.probe
                    && let Some(visible) = probe.visible
                {
                    let took = ms(visible.saturating_duration_since(probe.at));
                    self.terminal.probe = None;
                    let run = self.run();
                    run.list.push(json!(took));
                    run.index += 1;
                    let line_full = run.index.is_multiple_of(ECHO_LINE);
                    run.goto(4);
                    if line_full && let Some(term) = &self.terminal.term {
                        term.write(b"\r".to_vec());
                    }
                } else if run_stage_age(&self.scenario) > Duration::from_secs(3) {
                    fail("the echoed glyph never reached the screen");
                }
            }
            (Scenario::TermEcho, 4) if run_stage_age(&self.scenario) >= ECHO_PAUSE => {
                if self.run().index >= ECHO_KEYS {
                    let times: Vec<f64> =
                        self.run().list.iter().filter_map(Value::as_f64).collect();
                    let mut extra = Map::new();
                    extra.insert("keystrokes".into(), json!(times.len()));
                    insert_percentiles(&mut extra, "key_to_glyph_ms", &times, true);
                    self.run().notes.push(
                        "the key is written to the PTY of /bin/cat, the tty driver echoes it, \
                         the reader thread parses it, the UI snapshots the changed row, and the \
                         clock stops at the presented frame with the glyph; keys are 100 ms \
                         apart and a return is sent after every 50 (not counted)"
                            .into(),
                    );
                    self.finish(Some(ui), extra);
                } else {
                    self.run().goto(2);
                }
            }

            // term-resize: fill the scrollback, then make the window narrower.
            (Scenario::TermResize, 1) => {
                self.terminal_failed();
                let filled = self
                    .terminal
                    .term
                    .as_ref()
                    .is_some_and(|t| t.exited_at().is_some() && t.history >= SCROLLBACK - 1);
                if filled
                    && self.terminal.final_visible.is_some()
                    && run_stage_age(&self.scenario) >= SETTLE
                {
                    self.run().rss_before = metrics::rss_bytes();
                    self.run().start_size = ui.window_size();
                    self.terminal.resized_at = None;
                    self.terminal.resize_ms = None;
                    self.terminal.resize_visible = None;
                    self.begin_window();
                    self.run().mark = Some(Instant::now());
                    let (w, h) = ui.window_size();
                    ui.set_window_size(w - TERM_SHRINK, h);
                    self.run().goto(2);
                }
            }
            (Scenario::TermResize, 2) => {
                if let (Some(at), Some(visible), Some(took)) = (
                    self.terminal.resized_at,
                    self.terminal.resize_visible,
                    self.terminal.resize_ms,
                ) {
                    let start = self.run().mark.unwrap_or(now);
                    let from = self.terminal.resized_from.unwrap_or((0, 0));
                    let to = self
                        .terminal
                        .term
                        .as_ref()
                        .map_or((0, 0), |t| (t.cols, t.lines));
                    let mut extra = Map::new();
                    extra.insert("scrollback_lines".into(), json!(SCROLLBACK));
                    extra.insert("from".into(), json!(format!("{}x{}", from.0, from.1)));
                    extra.insert("to".into(), json!(format!("{}x{}", to.0, to.1)));
                    extra.insert(
                        "resize_done_ms".into(),
                        json!(ms(at.saturating_duration_since(start))),
                    );
                    extra.insert(
                        "resize_visible_ms".into(),
                        json!(ms(visible.saturating_duration_since(start))),
                    );
                    extra.insert("rss_full_bytes".into(), json!(self.run_ref_rss_before()));
                    self.run().notes.push(format!(
                        "10,000 lines of 156 characters fill the scrollback; the window is made \
                         {TERM_SHRINK:.0} px narrower with Ui::set_window_size; resize_done_ms \
                         is the call to the end of rio-vt's reflow (the reflow alone took \
                         {took:.2} ms), resize_visible_ms the first frame at the new size"
                    ));
                    self.finish(Some(ui), extra);
                }
            }
            _ => return false,
        }
        true
    }

    /// The `terminal` state: the window shows the output of a command with colors.
    pub(super) fn terminal_state_ready(&mut self) -> bool {
        self.terminal.term.as_ref().is_some_and(|t| {
            t.exited_at().is_some() && self.terminal.painted > 0 && t.row_text(0).len() > 1
        })
    }

    pub(super) fn terminal_state_command() -> (String, Vec<String>) {
        (
            "/bin/sh".into(),
            vec![
                "-c".into(),
                // The same in every app: a listing with colors, text styles, ANSI colors, a prompt.
                "CLICOLOR_FORCE=1 ls -laG /usr; \
                 printf '\\033[38;2;255;100;0mtrue color\\033[0m \\033[1mbold\\033[0m \\033[4munderline\\033[0m \\033[7minverse\\033[0m\\n'; \
                 printf 'ansi:'; for c in 1 2 3 4 5 6; do printf ' \\033[3%sm%s\\033[0m' $c color$c; done; printf '\\n$ '; exec cat"
                    .into(),
            ],
        )
    }
}
