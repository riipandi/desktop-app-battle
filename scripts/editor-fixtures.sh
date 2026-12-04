#!/usr/bin/env bash
# Generate deterministic text fixtures for the editor benchmarks.
#
# Usage: scripts/editor-fixtures.sh [out-dir]   (default: results/tmp/editor)
#
# Output:
#   plain.txt   10,000 lines of prose-like text (textarea scenarios)
#   sample.rs   10,000 lines of varied Rust: modules, structs, impls, enums,
#               match, traits, generics, closures, comments, strings, macros
#               (code editor scenarios; type-checks as a library crate)
#
# No randomness: a fixed linear congruential generator drives every choice, so
# the bytes are identical on every run and every machine. The script prints a
# SHA-256 for each file so you can compare runs.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'
}

case "${1:-}" in
  -h | --help)
    usage
    exit 0
    ;;
  -*) die "unknown option: $1 (see --help)" ;;
esac
[[ $# -le 1 ]] || {
  usage >&2
  exit 2
}

require_tool python3 "It ships with the Xcode Command Line Tools: xcode-select --install"

OUT="${1:-$ROOT/results/tmp/editor}"
mkdir -p "$OUT"

# -I: isolated mode, so nothing is imported from the current directory.
python3 -I - "$OUT" <<'PY'
import os
import sys

out_dir = sys.argv[1]
LINES = 10000


class Lcg:
    """Deterministic generator (Numerical Recipes constants)."""

    def __init__(self, seed):
        self.state = seed & 0xFFFFFFFF

    def next(self):
        self.state = (self.state * 1664525 + 1013904223) & 0xFFFFFFFF
        return self.state >> 8

    def below(self, n):
        return self.next() % n

    def pick(self, items):
        return items[self.below(len(items))]


# ---------------------------------------------------------------- plain.txt

WORDS = """
the of and to in a is that for it as was with be by on not he this are or his
from at which but have an had they you were their one all we can her has there
been if more when will would who so no out time people into only some could
these two may then do first any my now such like our over man me even most
made after also did many before must through back years where much your way
well down should because each just those state good very make world still own
see men work long get here between both life being under never day same another
know while last might us great old year off come since against go came right
used take three window frame render layout screen cursor buffer thread signal
paper garden river morning engine bridge letter market window silver winter
candle harbor meadow lantern compass thunder velvet copper amber orchard quiet
""".split()

OPENERS = ["Meanwhile,", "However,", "In practice,", "Later that day,",
           "As expected,", "Surprisingly,", "At first,", "Over time,"]


def plain_lines():
    rng = Lcg(20240607)
    lines = []
    while len(lines) < LINES:
        # A paragraph is 3..9 lines, followed by a blank line.
        for _ in range(3 + rng.below(7)):
            target = 55 + rng.below(60)
            parts = []
            length = 0
            first = True
            while length < target:
                word = rng.pick(WORDS)
                if first:
                    if rng.below(5) == 0:
                        word = rng.pick(OPENERS) + " " + word
                    word = word[0].upper() + word[1:]
                    first = False
                parts.append(word)
                length += len(word) + 1
                roll = rng.below(14)
                if roll == 0:
                    parts[-1] += ","
                    length += 1
                elif roll == 1 and length >= target - 20:
                    parts[-1] += "."
                    length += 1
                    first = True
            line = " ".join(parts).rstrip(",")
            if not line.endswith("."):
                line += "."
            lines.append(line)
            if len(lines) == LINES:
                return lines
        lines.append("")
    return lines[:LINES]


# ----------------------------------------------------------------- sample.rs

NOUNS = ["widget", "ticket", "invoice", "sensor", "packet", "folder",
         "session", "token", "gadget", "channel", "ledger", "marker"]

V_RECORD = r'''/// Inventory module number @N@ (@NOUN@ records).
pub mod inventory_@N@ {
    use std::fmt;

    /* A stored @NOUN@ with a weight and a few tags.
     * Tags are capped so the struct stays small. */
    #[derive(Debug, Clone, PartialEq)]
    pub struct Record {
        pub id: u32,
        pub name: String,
        pub weight: f64,
        tags: Vec<String>,
    }

    impl Record {
        /// Upper bound for the number of tags.
        pub const MAX_TAGS: usize = @C1@;

        pub fn new(id: u32, name: &str) -> Self {
            Self {
                id,
                name: name.to_string(),
                weight: 1.0 + (id % @C2@) as f64 / 10.0,
                tags: Vec::new(),
            }
        }

        pub fn with_tag(mut self, tag: &str) -> Self {
            if self.tags.len() < Self::MAX_TAGS {
                self.tags.push(tag.to_owned());
            }
            self
        }

        pub fn score(&self) -> f64 {
            // Heavier records with more tags score higher.
            let base = self.weight * (self.id as f64 + 1.0);
            base.sqrt() + self.tags.len() as f64 * 0.5
        }

        pub fn tags(&self) -> &[String] {
            &self.tags
        }
    }

    impl fmt::Display for Record {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "#{:05} {:<12} w={:.2} [{}]",
                self.id,
                self.name,
                self.weight,
                self.tags.join(",")
            )
        }
    }

    pub fn best<'a>(records: &'a [Record]) -> Option<&'a Record> {
        records
            .iter()
            .max_by(|a, b| a.score().partial_cmp(&b.score()).unwrap())
    }
}
'''

V_ENUM = r'''/// State machine number @N@ for a @NOUN@ loader.
pub mod state_@N@ {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Phase {
        Idle,
        Loading(u8),
        Ready { items: usize, cached: bool },
        Failed(i32),
    }

    impl Phase {
        pub fn next(self) -> Phase {
            match self {
                Phase::Idle => Phase::Loading(0),
                Phase::Loading(p) if p >= 100 => Phase::Ready {
                    items: @C1@,
                    cached: false,
                },
                Phase::Loading(p) => Phase::Loading(p.saturating_add(@C3@)),
                Phase::Ready { cached: true, .. } => Phase::Idle,
                Phase::Ready { items, .. } if items == 0 => Phase::Failed(-1),
                Phase::Ready { items, cached: false } => Phase::Ready {
                    items,
                    cached: true,
                },
                Phase::Failed(code) => Phase::Failed(code - 1),
            }
        }

        pub fn label(&self) -> &'static str {
            match *self {
                Phase::Idle => "idle",
                Phase::Loading(0..=49) => "starting",
                Phase::Loading(_) => "loading",
                Phase::Ready { .. } => "ready",
                Phase::Failed(_) => "failed",
            }
        }
    }

    pub fn drive(start: Phase, steps: usize) -> Vec<Phase> {
        let mut out = Vec::with_capacity(steps);
        let mut cur = start;
        for _ in 0..steps {
            out.push(cur);
            cur = cur.next();
        }
        out
    }

    pub fn count_ready(phases: &[Phase]) -> usize {
        phases
            .iter()
            .filter(|p| matches!(p, Phase::Ready { .. }))
            .count()
    }
}
'''

V_TRAIT = r'''/// Shapes for @NOUN@ layout, module @N@.
pub mod shapes_@N@ {
    use std::collections::HashMap;
    use std::fmt::Debug;

    pub trait Shape {
        fn area(&self) -> f64;

        fn name(&self) -> String {
            String::from("shape")
        }
    }

    #[derive(Debug)]
    pub struct Circle(pub f64);

    #[derive(Debug)]
    pub struct Rect {
        pub w: f64,
        pub h: f64,
    }

    impl Shape for Circle {
        fn area(&self) -> f64 {
            std::f64::consts::PI * self.0 * self.0
        }

        fn name(&self) -> String {
            "circle".into()
        }
    }

    impl Shape for Rect {
        fn area(&self) -> f64 {
            self.w * self.h
        }
    }

    pub fn total_area(shapes: &[Box<dyn Shape>]) -> f64 {
        shapes.iter().map(|s| s.area()).sum()
    }

    pub fn largest<T: Shape + Debug>(items: &[T]) -> Option<&T> {
        items.iter().fold(None, |best, x| match best {
            Some(b) if b.area() >= x.area() => Some(b),
            _ => Some(x),
        })
    }

    pub fn histogram<T, F>(items: &[T], key: F) -> HashMap<String, usize>
    where
        F: Fn(&T) -> String,
    {
        let mut map = HashMap::new();
        for item in items {
            *map.entry(key(item)).or_insert(0) += 1;
        }
        map
    }

    pub fn default_set() -> Vec<Box<dyn Shape>> {
        vec![
            Box::new(Circle(@C2@ as f64 / 4.0)),
            Box::new(Rect { w: @C1@ as f64, h: 2.5 }),
        ]
    }
}
'''

V_TEXT = r'''/// Text helpers, module @N@ ("@NOUN@" report).
pub mod text_@N@ {
    pub const BANNER: &str = "--- @NOUN@ report ---";
    pub const RAW: &str = r#"{"key": "value", "n": @C1@}"#;

    pub fn tokenize(input: &str) -> Vec<String> {
        input
            .split_whitespace()
            .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
            .filter(|w| !w.is_empty())
            .collect()
    }

    pub fn word_lengths(words: &[String]) -> Vec<usize> {
        words.iter().map(String::len).collect()
    }

    pub fn make_counter(step: u32) -> impl FnMut() -> u32 {
        let mut n = 0;
        move || {
            n += step;
            n
        }
    }

    pub fn escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\\' => out.push_str("\\\\"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    pub fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
        if b.len() > a.len() { b } else { a }
    }

    pub fn summary(text: &str) -> String {
        let words = tokenize(text);
        let total: usize = word_lengths(&words).iter().sum();
        format!("{} words, {} chars, avg {:.1}", words.len(), total, total as f64 / words.len().max(1) as f64)
    }
}
'''

V_UTIL = r'''/// Utilities, module @N@ (checksums, macros, parsing).
pub mod util_@N@ {
    pub static NAMES: [&str; 4] = ["alpha", "beta", "gamma", "delta"];
    pub const LIMIT: u64 = @C1@ * 1_000;

    macro_rules! square_sum {
        ($($x:expr),* $(,)?) => {
            0 $(+ $x * $x)*
        };
    }

    pub fn checksum(data: &[u8]) -> u32 {
        let mut a: u32 = 1;
        let mut b: u32 = 0;
        for &byte in data {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    pub fn sum_squares() -> i32 {
        square_sum!(1, 2, 3, @C3@)
    }

    pub fn fib(n: u32) -> u64 {
        let (mut a, mut b) = (0u64, 1u64);
        for _ in 0..n {
            let t = a.wrapping_add(b);
            a = b;
            b = t;
        }
        a
    }

    pub fn parse_pair(s: &str) -> Result<(i32, i32), String> {
        let mut parts = s.splitn(2, ',');
        let a = parts
            .next()
            .ok_or("missing first")?
            .trim()
            .parse::<i32>()
            .map_err(|e| e.to_string())?;
        let b = parts
            .next()
            .ok_or_else(|| "missing second".to_string())?
            .trim()
            .parse::<i32>()
            .map_err(|e| format!("bad second: {e}"))?;
        Ok((a, b))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn fib_small() {
            assert_eq!(fib(10), 55);
        }

        #[test]
        fn pair_roundtrip() {
            assert_eq!(parse_pair("3, 4"), Ok((3, 4)));
            assert!(parse_pair("x").is_err());
        }
    }
}
'''

VARIANTS = [V_RECORD, V_ENUM, V_TRAIT, V_TEXT, V_UTIL]

HEADER = """//! Deterministic sample file for the editor benchmarks.
//!
//! Generated by scripts/editor-fixtures.sh; do not edit by hand.
#![allow(dead_code, unused_macros)]
"""


def rust_lines():
    rng = Lcg(77031)
    lines = HEADER.splitlines()
    n = 1
    while True:
        template = VARIANTS[rng.below(len(VARIANTS))]
        block = (
            template.replace("@N@", "%03d" % n)
            .replace("@NOUN@", NOUNS[rng.below(len(NOUNS))])
            .replace("@C1@", str(2 + rng.below(30)))
            .replace("@C2@", str(3 + rng.below(9)))
            .replace("@C3@", str(1 + rng.below(40)))
        )
        new = [""] + block.splitlines()
        if len(lines) + len(new) > LINES - 2:
            break
        lines.extend(new)
        n += 1
    # Pad to exactly LINES lines with comment lines (still valid Rust).
    lines.append("")
    pad = 1
    while len(lines) < LINES:
        lines.append("// padding line %d: end of generated sample" % pad)
        pad += 1
    return lines


def write(name, lines):
    assert len(lines) == LINES, (name, len(lines))
    path = os.path.join(out_dir, name)
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")


write("plain.txt", plain_lines())
write("sample.rs", rust_lines())
PY

for f in plain.txt sample.rs; do
  [[ -f "$OUT/$f" ]] || die "missing output $OUT/$f"
  lines="$(wc -l <"$OUT/$f" | tr -d ' ')"
  [[ "$lines" == "10000" ]] || die "$f has $lines lines, expected 10000"
  if command -v shasum >/dev/null 2>&1; then
    sum="$(shasum -a 256 "$OUT/$f" | cut -d' ' -f1)"
  else
    sum="$(sha256sum "$OUT/$f" | cut -d' ' -f1)"
  fi
  info "$f: $lines lines, $(file_size "$OUT/$f") bytes, sha256 ${sum:0:16}"
done
info "wrote $OUT"
