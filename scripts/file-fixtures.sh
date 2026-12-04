#!/usr/bin/env bash
# Generate deterministic fixtures for the file-processing benchmarks (CSV, Markdown).
#
# Usage: scripts/file-fixtures.sh [out-dir]   (default: results/tmp/files)
#
# Output:
#   data.csv          100,000 rows x 12 columns, about 20 MB. Mixed types: integers, floats,
#                     dates, timestamps, booleans, and quoted strings containing commas,
#                     doubled quotes, and embedded newlines (RFC 4180, LF line endings)
#   data-bom.csv      small file starting with a UTF-8 byte order mark, with non-ASCII text
#   data-invalid.csv  small file containing invalid UTF-8 byte sequences
#   doc.md            about 1 MB of Markdown: headings, nested lists, task lists, tables,
#                     fenced code blocks in several languages, links, blockquotes, and
#                     image references to the PNG files written next to it
#   doc-img-1.png, doc-img-2.png, doc-img-3.png   128x128 gradients used by doc.md
#
# No randomness: a fixed linear congruential generator drives every choice, so the
# bytes are identical on every run. The script prints a SHA-256 for each file.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'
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

OUT="${1:-$ROOT/results/tmp/files}"
mkdir -p "$OUT"

# -I: isolated mode, so nothing is imported from the current directory.
python3 -I - "$OUT" <<'PY'
import datetime
import os
import struct
import sys
import zlib

out_dir = sys.argv[1]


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


def write_bytes(name, data):
    with open(os.path.join(out_dir, name), "wb") as fh:
        fh.write(data)


WORDS = """
the of and to in a is that for it as was with be by on not this are or from at
but have an they you were their one all we can her has there been if more when
will would who so no out time people into only some could these two may then do
first any my now such like our over made after also did many before must through
back where much your way well down should because each just those state good very
make world still own see work long get here between both life being under never
day same another know while last might great old year off come since against go
came right used take three window frame render layout screen cursor buffer thread
signal paper garden river morning engine bridge letter market silver winter candle
harbor meadow lantern compass thunder velvet copper amber orchard quiet
""".split()

FIRST = ["Ada", "Alan", "Grace", "Linus", "Margaret", "Dennis", "Barbara", "Ken",
         "Radia", "Donald", "Edsger", "Frances", "Guido", "Hedy", "Ivan", "Joan"]
LAST = ["Lovelace", "Turing", "Hopper", "Torvalds", "Hamilton", "Ritchie", "Liskov",
        "Thompson", "Perlman", "Knuth", "Dijkstra", "Allen", "van Rossum", "Lamarr",
        "Sutherland", "Clarke"]
CATEGORIES = ["hardware", "software", "services", "books", "toys", "garden", "office",
              "outdoor", "kitchen", "music"]
DOMAINS = ["example.com", "example.org", "example.net", "mail.test"]


def csv_field(value):
    s = str(value)
    if any(c in s for c in ',"\n\r'):
        return '"' + s.replace('"', '""') + '"'
    return s


def sentence(rng, words):
    return " ".join(rng.pick(WORDS) for _ in range(words))


# ------------------------------------------------------------------ data.csv

CSV_HEADER = ["id", "uuid", "name", "email", "age", "score", "balance", "signup_date",
              "last_seen", "category", "notes", "active"]
ROWS = 100000


def make_note(rng, i):
    kind = i % 7
    base = sentence(rng, 4 + rng.below(6))
    if kind == 0:
        return base + ", with a comma"
    if kind == 1:
        return 'said "%s" twice' % sentence(rng, 2) + " and " + base
    if kind == 2:
        return base + "\nsecond line: " + sentence(rng, 3 + rng.below(4))
    if kind == 3:
        return base + ' ("quoted, and comma")\nthird line'
    return base + " " + sentence(rng, 3 + rng.below(5))


def csv_rows(rng):
    epoch = datetime.date(2015, 1, 1).toordinal()
    for i in range(1, ROWS + 1):
        first, last = rng.pick(FIRST), rng.pick(LAST)
        # Names with a comma ("Last, First") exercise quoting in a second column.
        name = "%s, %s" % (last, first) if i % 11 == 0 else "%s %s" % (first, last)
        email = "%s.%s%d@%s" % (first.lower(), last.lower().replace(" ", ""), i, rng.pick(DOMAINS))
        uuid = "%08x-%04x-4%03x-%04x-%012x" % (
            rng.next() & 0xFFFFFFFF, rng.next() & 0xFFFF, rng.next() & 0xFFF,
            0x8000 | (rng.next() & 0x3FFF), (rng.next() << 16 ^ rng.next()) & 0xFFFFFFFFFFFF)
        age = 18 + rng.below(70)
        score = rng.below(1000000) / 10000.0
        balance = (rng.below(20000000) - 5000000) / 100.0
        signup = datetime.date.fromordinal(epoch + rng.below(3600))
        seen = datetime.datetime.combine(signup, datetime.time(0, 0)) + datetime.timedelta(
            seconds=rng.below(86400 * 400))
        yield [
            i, uuid, name, email, age, "%.4f" % score, "%.2f" % balance,
            signup.isoformat(), seen.strftime("%Y-%m-%dT%H:%M:%SZ"),
            rng.pick(CATEGORIES), make_note(rng, i), "true" if rng.below(3) else "false",
        ]


rng = Lcg(31415926)
with open(os.path.join(out_dir, "data.csv"), "w", encoding="utf-8", newline="\n") as fh:
    fh.write(",".join(CSV_HEADER) + "\n")
    for row in csv_rows(rng):
        fh.write(",".join(csv_field(v) for v in row) + "\n")

# ------------------------------------------------- data-bom.csv, data-invalid.csv

small_rows = [
    ["id", "name", "city", "note"],
    [1, "Zoë Müller", "Zürich", "umlauts: äöü ß"],
    [2, "田中 太郎", "東京", "日本語のメモ, with a comma"],
    [3, "علي حسن", "القاهرة", 'RTL "quoted" text'],
    [4, "Nguyễn Văn An", "Hà Nội", "tiếng Việt"],
    [5, "Ana García", "Málaga", "línea uno\nlínea dos"],
    [6, "Emoji Test", "Reykjavík", "family 👨‍👩‍👧 and flag 🇮🇸"],
    [7, "Plain Ascii", "London", "nothing special"],
]
bom = b"\xef\xbb\xbf" + "".join(
    ",".join(csv_field(v) for v in row) + "\n" for row in small_rows).encode("utf-8")
write_bytes("data-bom.csv", bom)

invalid = bytearray(b"id,name,city,note\n")
invalid += b"1,Valid Row,Paris,all good\n"
invalid += b"2,Bad Byte \xff\xfe,Berlin,lone 0xff 0xfe bytes\n"
invalid += b"3,Overlong \xc0\xaf,Madrid,overlong encoding of /\n"
invalid += b"4,Truncated \xe2\x82,Rome,cut-off three-byte sequence\n"
invalid += b"5,Latin-1 caf\xe9,Vienna,0xe9 alone is invalid UTF-8\n"
invalid += b"6,Valid Again,Oslo,\xc3\xa9 is fine\n"
invalid += b'7,"Quoted \xc3\x28 broken",Lisbon,"second \xa0\xa1 field"\n'
write_bytes("data-invalid.csv", bytes(invalid))

# ----------------------------------------------------------------- PNG images


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def png(size, pixel):
    rows = []
    for y in range(size):
        rows.append(b"\x00" + bytes(c for x in range(size) for c in pixel(x, y)))
    raw = b"".join(rows)
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 6))
            + chunk(b"IEND", b""))


S = 128
write_bytes("doc-img-1.png", png(S, lambda x, y: (x * 2 % 256, y * 2 % 256, 128)))
write_bytes("doc-img-2.png", png(S, lambda x, y: (255 - x * 2 % 256, 80, (x + y) % 256)))
write_bytes("doc-img-3.png", png(S, lambda x, y: (40, (x * y) % 256, 200 - y)))

# --------------------------------------------------------------------- doc.md

CODE = {
    "rust": '''fn checksum_@N@(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}''',
    "python": '''def moving_average_@N@(values, window=@K@):
    """Return the simple moving average of values."""
    out = []
    for i in range(len(values) - window + 1):
        out.append(sum(values[i:i + window]) / window)
    return out''',
    "javascript": '''const groupBy@N@ = (items, key) =>
  items.reduce((acc, item) => {
    (acc[item[key]] ||= []).push(item);
    return acc;
  }, {});''',
    "bash": '''#!/usr/bin/env bash
set -euo pipefail
for f in data/part-@N@-*.csv; do
  wc -l "$f"
done | sort -n | tail -n @K@''',
    "json": '''{
  "id": @N@,
  "name": "section-@N@",
  "tags": ["alpha", "beta", "gamma"],
  "limits": { "min": 1, "max": @K@ }
}''',
    "toml": '''[package]
name = "demo-@N@"
version = "0.@K@.0"

[dependencies]
serde = { version = "1", features = ["derive"] }''',
    "sql": '''SELECT category, COUNT(*) AS n, AVG(price) AS avg_price
FROM items
WHERE id % @K@ = 0
GROUP BY category
ORDER BY n DESC
LIMIT 10;''',
    "c": '''#include <stdio.h>

int main(void) {
    for (int i = 0; i < @K@; i++) {
        printf("row %d of section @N@\\n", i);
    }
    return 0;
}''',
    "yaml": '''name: build-@N@
on:
  push:
    branches: [main]
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4''',
    "html": '''<section id="s@N@">
  <h2 class="title">Section @N@</h2>
  <p>Hello, <em>world</em> &amp; friends.</p>
</section>''',
}
CODE_KEYS = list(CODE)


def md_section(rng, n):
    title = "%s %s" % (rng.pick(WORDS).capitalize(), rng.pick(WORDS))
    lines = ["## Section %d: %s" % (n, title), ""]
    lines.append("%s. See the [project page](https://example.com/p/%d), the "
                 "[reference][ref%d], or `inline_code_%d()`. **Bold %s** and *italic %s* "
                 "and ~~struck %s~~. %s." % (
                     sentence(rng, 18).capitalize(), n, n, n,
                     rng.pick(WORDS), rng.pick(WORDS), rng.pick(WORDS), sentence(rng, 14).capitalize()))
    lines.append("")
    lines.append("### Details %d.1" % n)
    lines.append("")
    for a in range(3):
        lines.append("- %s" % sentence(rng, 5 + rng.below(4)))
        for b in range(2):
            lines.append("  - %s" % sentence(rng, 4 + rng.below(4)))
            if (a + b) % 2 == 0:
                lines.append("    1. %s" % sentence(rng, 3))
                lines.append("    2. %s" % sentence(rng, 3))
    lines.append("")
    lines.append("- [x] %s" % sentence(rng, 4))
    lines.append("- [ ] %s" % sentence(rng, 4))
    lines.append("")
    lines.append("### Table %d.2" % n)
    lines.append("")
    lines.append("| Name | Count | Ratio | Notes |")
    lines.append("| :--- | ----: | :---: | ----- |")
    for r in range(4):
        lines.append("| %s | %d | %.2f | %s |" % (
            rng.pick(WORDS), rng.below(10000), rng.below(1000) / 1000.0, sentence(rng, 3)))
    lines.append("")
    lang = CODE_KEYS[n % len(CODE_KEYS)]
    lines.append("```" + lang)
    lines.extend(CODE[lang].replace("@N@", str(n)).replace("@K@", str(2 + rng.below(30))).splitlines())
    lines.append("```")
    lines.append("")
    lines.append("> %s." % sentence(rng, 12).capitalize())
    lines.append("> ")
    lines.append("> > %s." % sentence(rng, 8).capitalize())
    lines.append("")
    if n % 4 == 0:
        lines.append("![Figure %d: %s](doc-img-%d.png)" % (n, sentence(rng, 3), 1 + (n // 4) % 3))
        lines.append("")
    lines.append("[ref%d]: https://example.com/ref/%d" % (n, n))
    lines.append("")
    lines.append("---")
    lines.append("")
    return lines


rng = Lcg(2718281)
doc = ["# Sample document", "",
       "Deterministic Markdown fixture generated by `scripts/file-fixtures.sh`. "
       "It contains headings, lists, tables, code blocks, links, quotes, and images.", ""]
size = sum(len(x) + 1 for x in doc)
n = 1
TARGET = 1000000
while size < TARGET:
    section = md_section(rng, n)
    doc.extend(section)
    size += sum(len(x) + 1 for x in section)
    n += 1
write_bytes("doc.md", ("\n".join(doc) + "\n").encode("utf-8"))
PY

# term-10mb.txt: 10 MiB of terminal output for the embedded-terminal flood test. Lines mix plain
# text, 16/256/true-color SGR sequences, bold/underline attributes, and wide (CJK) characters.
python3 -I - "$OUT/term-10mb.txt" <<'PY'
import sys

target = 10 * 1024 * 1024
words = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel"]
parts, size, n = [], 0, 0
while size < target:
    w = words[n % len(words)]
    kind = n % 6
    if kind == 0:
        line = f"{n:08d} plain {w} " + "x" * (n % 60)
    elif kind == 1:
        line = f"\x1b[3{n % 8}m{n:08d} color16 {w}\x1b[0m"
    elif kind == 2:
        line = f"\x1b[38;5;{n % 256}m{n:08d} color256 {w}\x1b[0m"
    elif kind == 3:
        r, g, b = (n * 37) % 256, (n * 91) % 256, (n * 53) % 256
        line = f"\x1b[38;2;{r};{g};{b}m{n:08d} truecolor {w}\x1b[0m"
    elif kind == 4:
        line = f"\x1b[1m{n:08d} bold\x1b[0m \x1b[4munderline {w}\x1b[0m"
    else:
        line = f"{n:08d} wide 終端 テスト {w}"
    parts.append(line)
    size += len(line.encode("utf-8")) + 1
    n += 1
with open(sys.argv[1], "wb") as f:
    f.write(("\n".join(parts) + "\n").encode("utf-8"))
PY

FILES=(data.csv data-bom.csv data-invalid.csv doc.md doc-img-1.png doc-img-2.png doc-img-3.png term-10mb.txt)
for f in "${FILES[@]}"; do
  [[ -s "$OUT/$f" ]] || die "missing or empty output $OUT/$f"
  if command -v shasum >/dev/null 2>&1; then
    sum="$(shasum -a 256 "$OUT/$f" | cut -d' ' -f1)"
  else
    sum="$(sha256sum "$OUT/$f" | cut -d' ' -f1)"
  fi
  info "$f: $(file_size "$OUT/$f") bytes, sha256 ${sum:0:16}"
done

# Sanity checks on the contract: the BOM, the invalid bytes, and the data.csv size.
[[ "$(head -c 3 "$OUT/data-bom.csv" | od -An -tx1 | tr -d ' \n')" == "efbbbf" ]] || die "data-bom.csv lost its BOM"
if python3 -I -c 'import sys; open(sys.argv[1], "rb").read().decode("utf-8")' "$OUT/data-invalid.csv" 2>/dev/null; then
  die "data-invalid.csv is valid UTF-8, expected invalid bytes"
fi
size="$(file_size "$OUT/data.csv")"
((size > 15000000 && size < 26000000)) || die "data.csv is $size bytes, expected about 20 MB"
info "wrote $OUT"
