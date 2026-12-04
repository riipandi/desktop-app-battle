//! Terminal input encoder shared by the three bench apps (`rune`, `cpui`, `gpui`).
//!
//! `rio-vt` 0.5.32 parses PTY output but has no key, mouse, or paste encoders (KI-026). This file
//! turns plain input events into the bytes a terminal program expects on its stdin. It depends on
//! `std` only and defines its own event types, so every app copies it **unchanged** into
//! `apps/<key>-bench/src/term_input.rs` (`scripts/check-shared.sh` compares SHA-256 sums).
//!
//! Every function returns a `Vec<u8>`; an empty vector means "send nothing".
//!
//! # Mapping an app's events
//!
//! 1. Build [`Mods`] from the framework's modifier state (`shift`, `alt` = Option, `ctrl`, `meta` =
//!    Cmd). Cmd shortcuts (copy, paste, new window) belong to the app: handle them first and do not
//!    forward them. As a safety net, a printable key with `meta` set encodes to nothing.
//! 2. Text typed by the user, including IME commits and dead-key results, is already a `String`:
//!    call [`encode_text`]. If the framework reports a key press with both a key name and the
//!    produced text, use the text for printable keys (so layouts and Shift work) and the named
//!    [`Key`] for everything else.
//! 3. For a key with no text (Enter, arrows, F-keys) or one that must stay a key (Ctrl+C),
//!    map it to a [`Key`] and call [`encode_key`]. Pass the unshifted or shifted `char` for
//!    [`Key::Char`], whichever the layout produced; Shift is not applied again. Read `app_cursor`
//!    from the terminal's `Mode::APP_CURSOR` bit on every key press.
//! 4. Paste: read the clipboard string and call [`encode_paste`] with the terminal's
//!    `Mode::BRACKETED_PASTE` bit.
//! 5. Mouse: only when `Mode::MOUSE_*` is set; derive [`MouseMode`] from the mode bits (click
//!    1000, drag 1002, motion 1003, and `SGR_MOUSE` 1006) and call [`encode_mouse`] with the cell
//!    under the pointer (0-based column and row). Otherwise the mouse selects text.
//!
//! Not covered, on purpose: the kitty keyboard protocol, `modifyOtherKeys`, the keypad, focus
//! reports (1004), and the UTF-8 (1005) and urxvt (1015) mouse encodings. All three apps skip them
//! equally.

// Each app uses a subset of these items.
#![allow(dead_code)]

const ESC: u8 = 0x1b;

/// Modifier keys held during an event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    /// Option on macOS.
    pub alt: bool,
    pub ctrl: bool,
    /// Cmd on macOS, Windows key elsewhere.
    pub meta: bool,
}

impl Mods {
    pub const NONE: Mods = Mods {
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    };

    /// xterm modifier parameter: `1 + shift(1) + alt(2) + ctrl(4) + meta(8)`.
    fn param(self) -> u8 {
        1 + u8::from(self.shift)
            + 2 * u8::from(self.alt)
            + 4 * u8::from(self.ctrl)
            + 8 * u8::from(self.meta)
    }

    fn any(self) -> bool {
        self.shift || self.alt || self.ctrl || self.meta
    }
}

/// A key the terminal needs to see as a key, not as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printable key, as the layout produced it (`'a'`, `'A'`, `'/'`, `'é'`).
    Char(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// Function key `F1` to `F12`; other numbers encode to nothing.
    F(u8),
}

/// Printable text typed or committed by an input method: sent as UTF-8, unchanged.
pub fn encode_text(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// Encode one key press. `app_cursor` is DECCKM (`Mode::APP_CURSOR`): unmodified arrows, Home,
/// and End use `ESC O` instead of `ESC [`.
pub fn encode_key(key: Key, mods: Mods, app_cursor: bool) -> Vec<u8> {
    let mut out = Vec::new();
    match key {
        Key::Char(c) => {
            if mods.meta {
                return out;
            }
            if mods.alt {
                out.push(ESC);
            }
            if mods.ctrl
                && let Some(code) = ctrl_code(c)
            {
                out.push(code);
            } else {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
        Key::Enter => alt_prefixed(&mut out, mods, b"\r"),
        Key::Escape => alt_prefixed(&mut out, mods, &[ESC]),
        Key::Tab if mods.shift => {
            alt_prefixed(&mut out, mods, &[ESC]);
            out.extend_from_slice(b"[Z");
        }
        Key::Tab => alt_prefixed(&mut out, mods, b"\t"),
        // Ctrl+Backspace is ^H, as in xterm; everything else is DEL.
        Key::Backspace => alt_prefixed(&mut out, mods, if mods.ctrl { &[0x08] } else { &[0x7f] }),
        Key::Up => cursor_key(&mut out, mods, app_cursor, b'A'),
        Key::Down => cursor_key(&mut out, mods, app_cursor, b'B'),
        Key::Right => cursor_key(&mut out, mods, app_cursor, b'C'),
        Key::Left => cursor_key(&mut out, mods, app_cursor, b'D'),
        Key::Home => cursor_key(&mut out, mods, app_cursor, b'H'),
        Key::End => cursor_key(&mut out, mods, app_cursor, b'F'),
        Key::Insert => tilde_key(&mut out, mods, 2),
        Key::Delete => tilde_key(&mut out, mods, 3),
        Key::PageUp => tilde_key(&mut out, mods, 5),
        Key::PageDown => tilde_key(&mut out, mods, 6),
        Key::F(n @ 1..=4) => {
            // F1 to F4: `ESC O P..S`, or `ESC [ 1 ; m P..S` with modifiers.
            let final_byte = b'P' + (n - 1);
            if mods.any() {
                csi_modified(&mut out, 1, mods, final_byte);
            } else {
                out.extend_from_slice(&[ESC, b'O', final_byte]);
            }
        }
        Key::F(n @ 5..=12) => {
            const CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            tilde_key(&mut out, mods, CODES[usize::from(n - 5)]);
        }
        Key::F(_) => {}
    }
    out
}

/// Control code for Ctrl+`c`: letters give `0x01..=0x1a`, plus the standard punctuation.
fn ctrl_code(c: char) -> Option<u8> {
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        'A'..='Z' => Some(c as u8 - b'A' + 1),
        '@' | ' ' => Some(0x00),
        '[' => Some(0x1b),
        '\\' => Some(0x1c),
        ']' => Some(0x1d),
        '^' => Some(0x1e),
        '_' => Some(0x1f),
        '?' => Some(0x7f),
        _ => None,
    }
}

/// `bytes`, preceded by ESC when Alt is held.
fn alt_prefixed(out: &mut Vec<u8>, mods: Mods, bytes: &[u8]) {
    if mods.alt {
        out.push(ESC);
    }
    out.extend_from_slice(bytes);
}

/// `ESC [ <number> ; <mods> <final>`.
fn csi_modified(out: &mut Vec<u8>, number: u8, mods: Mods, final_byte: u8) {
    out.extend_from_slice(format!("\x1b[{number};{}", mods.param()).as_bytes());
    out.push(final_byte);
}

/// Arrows, Home, End: `ESC [ X`, `ESC O X` in application mode, `ESC [ 1 ; m X` with modifiers.
fn cursor_key(out: &mut Vec<u8>, mods: Mods, app_cursor: bool, final_byte: u8) {
    if mods.any() {
        csi_modified(out, 1, mods, final_byte);
    } else {
        out.extend_from_slice(&[ESC, if app_cursor { b'O' } else { b'[' }, final_byte]);
    }
}

/// Insert, Delete, PageUp, PageDown, F5 to F12: `ESC [ n ~`, `ESC [ n ; m ~` with modifiers.
fn tilde_key(out: &mut Vec<u8>, mods: Mods, number: u8) {
    if mods.any() {
        csi_modified(out, number, mods, b'~');
    } else {
        out.extend_from_slice(format!("\x1b[{number}~").as_bytes());
    }
}

const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";

/// Encode pasted text. With bracketed paste (`Mode::BRACKETED_PASTE`, DECSET 2004) the text is
/// wrapped in `ESC [ 200 ~` and `ESC [ 201 ~`, and any embedded `ESC [ 201 ~` is removed (repeatedly,
/// so a removal cannot assemble a new one) so the pasted text cannot end the paste early. Without
/// it, line breaks (`\r\n` and `\n`) become `\r`, as xterm does.
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    if !bracketed {
        return text.replace("\r\n", "\r").replace('\n', "\r").into_bytes();
    }
    let mut body = text.to_owned();
    while body.contains(PASTE_END) {
        body = body.replace(PASTE_END, "");
    }
    let mut out = Vec::with_capacity(body.len() + PASTE_START.len() + PASTE_END.len());
    out.extend_from_slice(PASTE_START.as_bytes());
    out.extend_from_slice(body.as_bytes());
    out.extend_from_slice(PASTE_END.as_bytes());
    out
}

/// Which mouse events the program asked for (DECSET 9/1000/1002/1003).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseTracking {
    /// No reporting: the mouse belongs to the app (text selection).
    Off,
    /// 1000: press, release, wheel.
    Click,
    /// 1002: click events plus motion while a button is held.
    Drag,
    /// 1003: click events plus all motion.
    Motion,
}

/// Mouse reporting state read from the terminal modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseMode {
    pub tracking: MouseTracking,
    /// DECSET 1006. When false, the X10 byte encoding is used (coordinates up to 223).
    pub sgr: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Press(MouseButton),
    Release(MouseButton),
    /// Pointer motion; `Some` while a button is held (a drag).
    Move(Option<MouseButton>),
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

/// A mouse event in terminal cells. `col` and `row` are 0-based, relative to the grid's top-left
/// visible cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub mods: Mods,
    pub col: u32,
    pub row: u32,
}

/// Encode a mouse event as an SGR (`ESC [ < b ; x ; y M|m`) or X10 (`ESC [ M b x y`) report.
/// Returns nothing when `mode.tracking` does not include this event. Shift adds 4 and Alt adds 8
/// to the button code, Ctrl adds 16; Cmd is ignored. X10 cannot address cells past column or row
/// 222, so those events are dropped.
pub fn encode_mouse(ev: MouseEvent, mode: MouseMode) -> Vec<u8> {
    let skipped = matches!(
        (mode.tracking, ev.kind),
        (MouseTracking::Off, _)
            | (MouseTracking::Click, MouseKind::Move(_))
            | (MouseTracking::Drag, MouseKind::Move(None))
    );
    if skipped {
        return Vec::new();
    }
    let button = |b: MouseButton| match b {
        MouseButton::Left => 0u16,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    // Base code and whether it is a release. X10 has no per-button release: it sends 3.
    let (base, release) = match ev.kind {
        MouseKind::Press(b) => (button(b), false),
        MouseKind::Release(b) => (button(b), true),
        MouseKind::Move(Some(b)) => (button(b) + 32, false),
        MouseKind::Move(None) => (3 + 32, false),
        MouseKind::WheelUp => (64, false),
        MouseKind::WheelDown => (65, false),
        MouseKind::WheelLeft => (66, false),
        MouseKind::WheelRight => (67, false),
    };
    let mod_bits =
        4 * u16::from(ev.mods.shift) + 8 * u16::from(ev.mods.alt) + 16 * u16::from(ev.mods.ctrl);
    if mode.sgr {
        let code = base + mod_bits;
        let last = if release { 'm' } else { 'M' };
        return format!(
            "\x1b[<{code};{};{}{last}",
            ev.col.saturating_add(1),
            ev.row.saturating_add(1)
        )
        .into_bytes();
    }
    let code = if release {
        3 + mod_bits
    } else {
        base + mod_bits
    };
    // Each X10 field is one byte holding 32 + value, so the largest cell is 255 - 32 = 223 (1-based).
    let (Some(cx), Some(cy)) = (x10_byte(ev.col), x10_byte(ev.row)) else {
        return Vec::new();
    };
    vec![ESC, b'[', b'M', 32 + code as u8, cx, cy]
}

/// X10 byte for a 0-based cell index: 32 + (index + 1).
fn x10_byte(index: u32) -> Option<u8> {
    u8::try_from(index.checked_add(33)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods::NONE;
    const SHIFT: Mods = Mods {
        shift: true,
        ..Mods::NONE
    };
    const ALT: Mods = Mods {
        alt: true,
        ..Mods::NONE
    };
    const CTRL: Mods = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    const META: Mods = Mods {
        meta: true,
        ..Mods::NONE
    };

    fn key(k: Key, m: Mods) -> Vec<u8> {
        encode_key(k, m, false)
    }

    fn bytes(s: &str) -> Vec<u8> {
        s.as_bytes().to_vec()
    }

    #[test]
    fn text_is_utf8_unchanged() {
        assert_eq!(encode_text("abc"), b"abc");
        assert_eq!(encode_text("日本語"), "日本語".as_bytes());
        assert_eq!(encode_text("👨‍👩‍👧"), "👨‍👩‍👧".as_bytes());
        assert_eq!(encode_text(""), b"");
    }

    #[test]
    fn printable_chars() {
        assert_eq!(key(Key::Char('a'), NONE), b"a");
        assert_eq!(key(Key::Char('A'), SHIFT), b"A");
        assert_eq!(key(Key::Char('é'), NONE), "é".as_bytes());
        assert_eq!(key(Key::Char('日'), NONE), "日".as_bytes());
    }

    #[test]
    fn ctrl_letters_give_control_codes() {
        assert_eq!(key(Key::Char('a'), CTRL), [0x01]);
        assert_eq!(key(Key::Char('c'), CTRL), [0x03]);
        assert_eq!(key(Key::Char('d'), CTRL), [0x04]);
        assert_eq!(key(Key::Char('z'), CTRL), [0x1a]);
        assert_eq!(key(Key::Char('C'), CTRL), [0x03]);
        let ctrl_shift = Mods {
            ctrl: true,
            shift: true,
            ..NONE
        };
        assert_eq!(key(Key::Char('C'), ctrl_shift), [0x03]);
    }

    #[test]
    fn ctrl_punctuation_codes() {
        assert_eq!(key(Key::Char(' '), CTRL), [0x00]);
        assert_eq!(key(Key::Char('@'), CTRL), [0x00]);
        assert_eq!(key(Key::Char('['), CTRL), [0x1b]);
        assert_eq!(key(Key::Char('\\'), CTRL), [0x1c]);
        assert_eq!(key(Key::Char(']'), CTRL), [0x1d]);
        assert_eq!(key(Key::Char('^'), CTRL), [0x1e]);
        assert_eq!(key(Key::Char('_'), CTRL), [0x1f]);
        assert_eq!(key(Key::Char('?'), CTRL), [0x7f]);
    }

    #[test]
    fn ctrl_without_a_control_code_sends_the_char() {
        assert_eq!(key(Key::Char('1'), CTRL), b"1");
        assert_eq!(key(Key::Char('é'), CTRL), "é".as_bytes());
    }

    #[test]
    fn alt_is_an_esc_prefix() {
        assert_eq!(key(Key::Char('b'), ALT), b"\x1bb");
        assert_eq!(key(Key::Char('é'), ALT), "\u{1b}é".as_bytes());
        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            ..NONE
        };
        assert_eq!(key(Key::Char('a'), ctrl_alt), [0x1b, 0x01]);
        assert_eq!(key(Key::Enter, ALT), b"\x1b\r");
        assert_eq!(key(Key::Tab, ALT), b"\x1b\t");
        assert_eq!(key(Key::Backspace, ALT), [0x1b, 0x7f]);
        assert_eq!(key(Key::Escape, ALT), [0x1b, 0x1b]);
    }

    #[test]
    fn meta_on_a_printable_key_sends_nothing() {
        assert_eq!(key(Key::Char('c'), META), b"");
        let meta_ctrl = Mods {
            meta: true,
            ctrl: true,
            ..NONE
        };
        assert_eq!(key(Key::Char('c'), meta_ctrl), b"");
    }

    #[test]
    fn enter_tab_backspace_escape() {
        assert_eq!(key(Key::Enter, NONE), b"\r");
        assert_eq!(key(Key::Enter, SHIFT), b"\r");
        assert_eq!(key(Key::Tab, NONE), b"\t");
        assert_eq!(key(Key::Tab, SHIFT), b"\x1b[Z");
        assert_eq!(key(Key::Backspace, NONE), [0x7f]);
        assert_eq!(key(Key::Backspace, SHIFT), [0x7f]);
        assert_eq!(key(Key::Backspace, CTRL), [0x08]);
        assert_eq!(key(Key::Escape, NONE), [0x1b]);
    }

    #[test]
    fn arrows_normal_and_application_mode() {
        for (k, f) in [
            (Key::Up, 'A'),
            (Key::Down, 'B'),
            (Key::Right, 'C'),
            (Key::Left, 'D'),
        ] {
            assert_eq!(encode_key(k, NONE, false), bytes(&format!("\x1b[{f}")));
            assert_eq!(encode_key(k, NONE, true), bytes(&format!("\x1bO{f}")));
        }
    }

    #[test]
    fn home_and_end_normal_and_application_mode() {
        assert_eq!(encode_key(Key::Home, NONE, false), b"\x1b[H");
        assert_eq!(encode_key(Key::End, NONE, false), b"\x1b[F");
        assert_eq!(encode_key(Key::Home, NONE, true), b"\x1bOH");
        assert_eq!(encode_key(Key::End, NONE, true), b"\x1bOF");
    }

    #[test]
    fn modified_cursor_keys_use_csi_even_in_application_mode() {
        // Parameter = 1 + shift(1) + alt(2) + ctrl(4) + meta(8).
        for app in [false, true] {
            assert_eq!(encode_key(Key::Up, SHIFT, app), b"\x1b[1;2A");
            assert_eq!(encode_key(Key::Down, ALT, app), b"\x1b[1;3B");
            assert_eq!(encode_key(Key::Right, CTRL, app), b"\x1b[1;5C");
            assert_eq!(encode_key(Key::Left, META, app), b"\x1b[1;9D");
            assert_eq!(encode_key(Key::Home, SHIFT, app), b"\x1b[1;2H");
            assert_eq!(encode_key(Key::End, CTRL, app), b"\x1b[1;5F");
        }
        let shift_alt = Mods {
            shift: true,
            alt: true,
            ..NONE
        };
        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            ..NONE
        };
        let all = Mods {
            shift: true,
            alt: true,
            ctrl: true,
            meta: true,
        };
        assert_eq!(key(Key::Up, shift_alt), b"\x1b[1;4A");
        assert_eq!(key(Key::Left, ctrl_alt), b"\x1b[1;7D");
        assert_eq!(key(Key::Right, all), b"\x1b[1;16C");
    }

    #[test]
    fn insert_delete_page_keys() {
        assert_eq!(key(Key::Insert, NONE), b"\x1b[2~");
        assert_eq!(key(Key::Delete, NONE), b"\x1b[3~");
        assert_eq!(key(Key::PageUp, NONE), b"\x1b[5~");
        assert_eq!(key(Key::PageDown, NONE), b"\x1b[6~");
        // Application cursor mode does not change them.
        assert_eq!(encode_key(Key::PageUp, NONE, true), b"\x1b[5~");
        assert_eq!(key(Key::Delete, SHIFT), b"\x1b[3;2~");
        assert_eq!(key(Key::PageDown, CTRL), b"\x1b[6;5~");
        assert_eq!(key(Key::Insert, ALT), b"\x1b[2;3~");
        assert_eq!(key(Key::PageUp, META), b"\x1b[5;9~");
    }

    #[test]
    fn function_keys_unmodified() {
        let expected = [
            "\x1bOP", "\x1bOQ", "\x1bOR", "\x1bOS", "\x1b[15~", "\x1b[17~", "\x1b[18~", "\x1b[19~",
            "\x1b[20~", "\x1b[21~", "\x1b[23~", "\x1b[24~",
        ];
        for (i, want) in expected.iter().enumerate() {
            assert_eq!(key(Key::F(i as u8 + 1), NONE), bytes(want), "F{}", i + 1);
        }
    }

    #[test]
    fn function_keys_with_modifiers() {
        assert_eq!(key(Key::F(1), SHIFT), b"\x1b[1;2P");
        assert_eq!(key(Key::F(2), ALT), b"\x1b[1;3Q");
        assert_eq!(key(Key::F(3), CTRL), b"\x1b[1;5R");
        assert_eq!(key(Key::F(4), META), b"\x1b[1;9S");
        assert_eq!(key(Key::F(5), SHIFT), b"\x1b[15;2~");
        assert_eq!(key(Key::F(6), CTRL), b"\x1b[17;5~");
        assert_eq!(key(Key::F(10), ALT), b"\x1b[21;3~");
        assert_eq!(
            key(
                Key::F(12),
                Mods {
                    shift: true,
                    ctrl: true,
                    ..NONE
                }
            ),
            b"\x1b[24;6~"
        );
        // Application cursor mode does not change F1 to F4.
        assert_eq!(encode_key(Key::F(1), NONE, true), b"\x1bOP");
    }

    #[test]
    fn out_of_range_function_keys_send_nothing() {
        assert_eq!(key(Key::F(0), NONE), b"");
        assert_eq!(key(Key::F(13), NONE), b"");
        assert_eq!(key(Key::F(255), SHIFT), b"");
    }

    #[test]
    fn bracketed_paste_wraps_the_text() {
        assert_eq!(encode_paste("ls -la", true), b"\x1b[200~ls -la\x1b[201~");
        assert_eq!(
            encode_paste("a\nb\r\nc", true),
            b"\x1b[200~a\nb\r\nc\x1b[201~"
        );
        assert_eq!(encode_paste("", true), b"\x1b[200~\x1b[201~");
    }

    #[test]
    fn bracketed_paste_strips_the_end_marker() {
        assert_eq!(encode_paste("a\x1b[201~b", true), b"\x1b[200~ab\x1b[201~");
        assert_eq!(
            encode_paste("\x1b[201~\x1b[201~", true),
            b"\x1b[200~\x1b[201~"
        );
        // Removing the inner marker must not assemble a new one.
        assert_eq!(
            encode_paste("\x1b[2\x1b[201~01~rm", true),
            b"\x1b[200~rm\x1b[201~"
        );
        // Other escape sequences are left alone.
        assert_eq!(
            encode_paste("\x1b[31mred", true),
            b"\x1b[200~\x1b[31mred\x1b[201~"
        );
    }

    #[test]
    fn plain_paste_turns_line_breaks_into_carriage_returns() {
        assert_eq!(encode_paste("a\nb", false), b"a\rb");
        assert_eq!(encode_paste("a\r\nb", false), b"a\rb");
        assert_eq!(encode_paste("a\rb\n\nc", false), b"a\rb\r\rc");
        assert_eq!(encode_paste("日本\n", false), "日本\r".as_bytes());
        assert_eq!(encode_paste("x\x1b[201~y", false), b"x\x1b[201~y");
    }

    const SGR_DRAG: MouseMode = MouseMode {
        tracking: MouseTracking::Drag,
        sgr: true,
    };
    const SGR_CLICK: MouseMode = MouseMode {
        tracking: MouseTracking::Click,
        sgr: true,
    };
    const SGR_MOTION: MouseMode = MouseMode {
        tracking: MouseTracking::Motion,
        sgr: true,
    };
    const X10_CLICK: MouseMode = MouseMode {
        tracking: MouseTracking::Click,
        sgr: false,
    };
    const X10_MOTION: MouseMode = MouseMode {
        tracking: MouseTracking::Motion,
        sgr: false,
    };
    const OFF: MouseMode = MouseMode {
        tracking: MouseTracking::Off,
        sgr: true,
    };

    fn ev(kind: MouseKind, mods: Mods, col: u32, row: u32) -> MouseEvent {
        MouseEvent {
            kind,
            mods,
            col,
            row,
        }
    }

    use MouseButton::{Left, Middle, Right};

    #[test]
    fn sgr_press_and_release() {
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, 0, 0), SGR_CLICK),
            b"\x1b[<0;1;1M"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Middle), NONE, 9, 4), SGR_CLICK),
            b"\x1b[<1;10;5M"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Right), NONE, 79, 23), SGR_CLICK),
            b"\x1b[<2;80;24M"
        );
        // Release keeps the button and ends with `m`.
        assert_eq!(
            encode_mouse(ev(MouseKind::Release(Left), NONE, 0, 0), SGR_CLICK),
            b"\x1b[<0;1;1m"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Release(Right), NONE, 5, 6), SGR_CLICK),
            b"\x1b[<2;6;7m"
        );
        // SGR has no coordinate limit.
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, 299, 999), SGR_CLICK),
            b"\x1b[<0;300;1000M"
        );
    }

    #[test]
    fn sgr_modifiers() {
        let press = |m| encode_mouse(ev(MouseKind::Press(Left), m, 0, 0), SGR_CLICK);
        assert_eq!(press(SHIFT), b"\x1b[<4;1;1M");
        assert_eq!(press(ALT), b"\x1b[<8;1;1M");
        assert_eq!(press(CTRL), b"\x1b[<16;1;1M");
        assert_eq!(
            press(Mods {
                shift: true,
                alt: true,
                ctrl: true,
                meta: false
            }),
            b"\x1b[<28;1;1M"
        );
        // Cmd is not part of the protocol.
        assert_eq!(press(META), b"\x1b[<0;1;1M");
    }

    #[test]
    fn sgr_wheel() {
        let wheel = |k, m| encode_mouse(ev(k, m, 2, 3), SGR_CLICK);
        assert_eq!(wheel(MouseKind::WheelUp, NONE), b"\x1b[<64;3;4M");
        assert_eq!(wheel(MouseKind::WheelDown, NONE), b"\x1b[<65;3;4M");
        assert_eq!(wheel(MouseKind::WheelLeft, NONE), b"\x1b[<66;3;4M");
        assert_eq!(wheel(MouseKind::WheelRight, NONE), b"\x1b[<67;3;4M");
        assert_eq!(wheel(MouseKind::WheelUp, SHIFT), b"\x1b[<68;3;4M");
        assert_eq!(wheel(MouseKind::WheelDown, CTRL), b"\x1b[<81;3;4M");
    }

    #[test]
    fn sgr_motion() {
        // A drag adds 32 to the button; motion with no button is 35.
        let drag = ev(MouseKind::Move(Some(Left)), NONE, 4, 5);
        assert_eq!(encode_mouse(drag, SGR_DRAG), b"\x1b[<32;5;6M");
        assert_eq!(encode_mouse(drag, SGR_MOTION), b"\x1b[<32;5;6M");
        let right = ev(MouseKind::Move(Some(Right)), SHIFT, 4, 5);
        assert_eq!(encode_mouse(right, SGR_MOTION), b"\x1b[<38;5;6M");
        let hover = ev(MouseKind::Move(None), NONE, 7, 8);
        assert_eq!(encode_mouse(hover, SGR_MOTION), b"\x1b[<35;8;9M");
        let hover_ctrl = ev(MouseKind::Move(None), CTRL, 7, 8);
        assert_eq!(encode_mouse(hover_ctrl, SGR_MOTION), b"\x1b[<51;8;9M");
    }

    #[test]
    fn tracking_level_filters_events() {
        let press = ev(MouseKind::Press(Left), NONE, 0, 0);
        let wheel = ev(MouseKind::WheelUp, NONE, 0, 0);
        let drag = ev(MouseKind::Move(Some(Left)), NONE, 0, 0);
        let hover = ev(MouseKind::Move(None), NONE, 0, 0);
        let release = ev(MouseKind::Release(Left), NONE, 0, 0);
        // Off sends nothing.
        for e in [press, wheel, drag, hover, release] {
            assert_eq!(encode_mouse(e, OFF), b"");
        }
        // Click: no motion at all.
        assert!(!encode_mouse(press, SGR_CLICK).is_empty());
        assert!(!encode_mouse(release, SGR_CLICK).is_empty());
        assert!(!encode_mouse(wheel, SGR_CLICK).is_empty());
        assert_eq!(encode_mouse(drag, SGR_CLICK), b"");
        assert_eq!(encode_mouse(hover, SGR_CLICK), b"");
        // Drag: motion only with a button held.
        assert!(!encode_mouse(drag, SGR_DRAG).is_empty());
        assert_eq!(encode_mouse(hover, SGR_DRAG), b"");
        // Motion: everything.
        assert!(!encode_mouse(drag, SGR_MOTION).is_empty());
        assert!(!encode_mouse(hover, SGR_MOTION).is_empty());
    }

    #[test]
    fn x10_press_release_and_wheel() {
        // `ESC [ M`, then 32 + button, 32 + column, 32 + row (columns and rows 1-based).
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, 0, 0), X10_CLICK),
            b"\x1b[M !!"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Middle), NONE, 1, 2), X10_CLICK),
            b"\x1b[M!\"#"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Right), NONE, 9, 9), X10_CLICK),
            b"\x1b[M\"**"
        );
        // Release has no button: code 3.
        assert_eq!(
            encode_mouse(ev(MouseKind::Release(Left), NONE, 0, 0), X10_CLICK),
            b"\x1b[M#!!"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Release(Right), NONE, 0, 0), X10_CLICK),
            b"\x1b[M#!!"
        );
        // Wheel: 64 / 65 plus 32.
        assert_eq!(
            encode_mouse(ev(MouseKind::WheelUp, NONE, 0, 0), X10_CLICK),
            b"\x1b[M`!!"
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::WheelDown, NONE, 0, 0), X10_CLICK),
            b"\x1b[Ma!!"
        );
    }

    #[test]
    fn x10_modifiers_and_motion() {
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), SHIFT, 0, 0), X10_CLICK),
            [0x1b, b'[', b'M', 36, 33, 33]
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), ALT, 0, 0), X10_CLICK),
            [0x1b, b'[', b'M', 40, 33, 33]
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), CTRL, 0, 0), X10_CLICK),
            [0x1b, b'[', b'M', 48, 33, 33]
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Release(Left), CTRL, 0, 0), X10_CLICK),
            [0x1b, b'[', b'M', 51, 33, 33]
        );
        // Motion: 32 + 32 for a left drag, 35 + 32 for hover.
        assert_eq!(
            encode_mouse(ev(MouseKind::Move(Some(Left)), NONE, 0, 0), X10_MOTION),
            [0x1b, b'[', b'M', 64, 33, 33]
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Move(None), NONE, 0, 0), X10_MOTION),
            [0x1b, b'[', b'M', 67, 33, 33]
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Move(None), NONE, 0, 0), X10_CLICK),
            b""
        );
    }

    #[test]
    fn x10_drops_cells_it_cannot_address() {
        // 1-based cell 223 is the last one: 32 + 223 = 255.
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, 222, 0), X10_CLICK),
            [0x1b, b'[', b'M', 32, 255, 33]
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, 223, 0), X10_CLICK),
            b""
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, 0, 223), X10_CLICK),
            b""
        );
        assert_eq!(
            encode_mouse(ev(MouseKind::Press(Left), NONE, u32::MAX, 0), X10_CLICK),
            b""
        );
    }
}
