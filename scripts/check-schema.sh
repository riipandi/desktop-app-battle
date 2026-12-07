#!/usr/bin/env bash
# Validate scenario JSON lines against docs/scenario-schema.md.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME <file.jsonl|-> [scenario]
       $SCRIPT_NAME --self-test

Check every line of the file (or stdin with -) against docs/scenario-schema.md:
common fields present, schema == 1, number/integer/string/array types, and the
scenario-specific fields from the table. A field may be null only when "notes"
is a non-empty string. Blank lines are skipped. Lines written by
bench-scenario.sh (the app's JSON under "app") are unwrapped first.

With [scenario], every line must also have that "scenario" value. Without it
the scenario is read from each line. Scenarios not in the schema table
(tray-anim and the phase 2 scenarios still missing) are checked for the common fields only.

Prints one message per problem to stderr ("line N: <scenario>: <field>: ...").
Exit status: 0 all lines valid, 1 invalid lines or no lines, 2 usage error.

Options:
  --self-test   Run the built-in good/bad line checks
  -h, --help    Show this help
USAGE
}

# jq program: reads raw lines, prints one message per problem.
# Type names: num, int, str, bool, numarr, enum:a,b,c
read -r -d '' JQ_PROG <<'JQ' || true
def common: {
  key: "enum:rune,cpui,gpui,gpui-fast", scenario: "str", schema: "int",
  first_frame_ms: "num", rss_bytes: "int", cpu_percent: "num", window_ms: "num",
  frames: "int", frame_ms_p50: "num", frame_ms_p95: "num", frame_ms_p99: "num",
  frame_ms_max: "num", dropped_frames: "int", refresh_hz: "num"
};
def extra: {
  idle: {},
  scroll: {rows: "int", rows_per_s: "num"},
  multiwindow: {children: "int", open_ms_each: "numarr", open_ms_total: "num",
    rss_before_bytes: "int", rss_after_bytes: "int"},
  "db-load": {rows: "int", query_done_ms: "num", rows_visible_ms: "num"},
  "db-search": {keystrokes: "int", query: "str", key_to_visible_ms_p50: "num",
    key_to_visible_ms_max: "num", key_to_done_ms_p50: "num", final_rows: "int"},
  "db-write": {rows_inserted: "int", write_done_ms: "num", rows_visible_ms: "num"},
  "table-sort": {rows: "int", column: "str", sort_done_ms: "num", rows_visible_ms: "num"},
  "table-resize": {column: "str", from_px: "num", to_px: "num"},
  "sidebar-toggle": {toggles: "int", animation_ms: "num", toggle_to_visible_ms_p50: "num"},
  "http-load": {rows: "int", fetch_done_ms: "num", rows_visible_ms: "num",
    client: "enum:ureq,native"},
  "http-concurrent": {requests: "int", concurrency: "int", all_done_ms: "num",
    client: "enum:ureq,native"},
  "http-slow": {delay_ms: "int", fetch_done_ms: "num"},
  "update-check": {check_ms: "num", verify_ms: "num",
    result: "enum:up_to_date,update_available", signature_valid: "bool"},
  "update-install": {download_ms: "num", install_ms: "num", signature_valid: "bool",
    installed: "bool"},
  routes: {routes: "int", passes: "int", cold_visible_ms_each: "numarr",
    cold_visible_ms_max: "num", warm_visible_ms_p50: "num", warm_visible_ms_p95: "num",
    warm_visible_ms_max: "num", rss_start_bytes: "int", rss_after_bytes: "int",
    rss_growth_bytes: "int"},
  "theme-switch": {windows: "int", switches: "int", switch_visible_ms_p50: "num",
    switch_visible_ms_max: "num", file_load_ms: "num", file_visible_ms: "num"},
  "textarea-type": {lines: "int", keystrokes: "int", keys_per_s: "num",
    key_to_frame_ms_p50: "num", key_to_frame_ms_p95: "num", key_to_frame_ms_p99: "num",
    key_to_frame_ms_max: "num"},
  "editor-open": {lines: "int", open_done_ms: "num", open_visible_ms: "num"},
  "editor-type": {lines: "int", keystrokes: "int", keys_per_s: "num",
    key_to_frame_ms_p50: "num", key_to_frame_ms_p95: "num", key_to_frame_ms_p99: "num",
    key_to_frame_ms_max: "num", bulk_delete_visible_ms: "num", bulk_undo_visible_ms: "num"},
  "editor-scroll": {lines: "int", lines_per_s: "num", duration_s: "num"},
  "input-latency": {clicks: "int", keystrokes: "int", click_to_frame_ms_p50: "num",
    click_to_frame_ms_p95: "num", click_to_frame_ms_p99: "num", key_to_frame_ms_p50: "num",
    key_to_frame_ms_p95: "num", key_to_frame_ms_p99: "num"},
  "layout-stress": {nodes: "int", first_layout_ms: "num", first_visible_ms: "num",
    resize_layout_ms: "num", resize_visible_ms: "num", leaf_layout_ms: "num",
    leaf_visible_ms: "num"},
  resize: {from: "str", to: "str", steps: "int", artifacts: "int"},
  images: {images: "int", decode_done_ms: "num", first_visible_ms: "num",
    rss_before_bytes: "int", rss_after_bytes: "int"},
  "panic-bg": {panicked: "bool", ui_alive: "bool", error_shown: "bool", error_visible_ms: "num"},
  "csv-load": {rows: "int", columns: "int", file_bytes: "int", parse_done_ms: "num",
    first_visible_ms: "num", rows_visible_ms: "num"},
  "csv-sort": {rows: "int", column: "str", sort_done_ms: "num", rows_visible_ms: "num"},
  "md-load": {bytes: "int", blocks: "int", images: "int", parse_done_ms: "num",
    first_visible_ms: "num", rss_before_bytes: "int", rss_after_bytes: "int"},
  "md-scroll": {bytes: "int", px_per_s: "num", duration_s: "num", rss_before_bytes: "int",
    rss_after_bytes: "int"},
  "file-watch": {writes: "int", write_to_visible_ms_p50: "num", write_to_visible_ms_max: "num",
    watcher: "str"},
  "chart-stream": {series: "int", history_points: "int", points_per_s: "num", duration_s: "num",
    points_appended: "int", rss_start_bytes: "int", rss_growth_bytes: "int"},
  "chart-interact": {points: "int", hover_probes: "int", hover_to_visible_ms_p50: "num",
    hover_to_visible_ms_p95: "num", hover_to_visible_ms_max: "num", pan_zoom_ms: "num"},
  "term-flood": {bytes: "int", scrollback_lines: "int", drain_done_ms: "num",
    drain_visible_ms: "num"},
  "term-echo": {keystrokes: "int", key_to_glyph_ms_p50: "num", key_to_glyph_ms_p95: "num",
    key_to_glyph_ms_p99: "num", key_to_glyph_ms_max: "num"},
  "term-resize": {scrollback_lines: "int", from: "str", to: "str", resize_done_ms: "num",
    resize_visible_ms: "num", rss_full_bytes: "int"},
  webview: {url: "str", embedded: "bool", load_ms: "num", rss_before_bytes: "int",
    rss_after_bytes: "int", processes_before: "int", processes_after: "int",
    js_to_rust_ok: "bool", rust_to_js_ok: "bool"}
};
def ok($t):
  if $t == "num" then type == "number"
  elif $t == "int" then type == "number" and . == floor
  elif $t == "str" then type == "string"
  elif $t == "bool" then type == "boolean"
  elif $t == "numarr" then type == "array" and all(.[]; type == "number")
  elif ($t | startswith("enum:")) then . as $v | ($t[5:] | split(",") | index($v)) != null
  else false end;
def want($t):
  if $t == "numarr" then "array of numbers"
  elif $t == "int" then "integer"
  elif $t == "num" then "number"
  elif $t == "str" then "string"
  elif $t == "bool" then "boolean"
  else "one of " + $t[5:] end;

. as $raw
| input_line_number as $n
| select($raw | test("\\S"))
| (try ($raw | fromjson) catch null) as $parsed
| if ($parsed | type) != "object" then
    "line \($n): not a JSON object"
  else
    (if ($parsed.app | type) == "object" and ($parsed | has("run")) then $parsed.app else $parsed end) as $o
    | ($o.scenario // "?") as $seen
    | (if $want != "" then $want else $seen end) as $sc
    | "line \($n): \($sc): " as $p
    | ($o.notes | type == "string" and length > 0) as $has_notes
    | (
        (if $want != "" and $seen != $want then ["scenario: expected \($want), got \($seen)"] else [] end),
        (if ($o | has("schema")) and $o.schema != 1 then ["schema: expected 1, got \($o.schema)"] else [] end),
        (if ($o | has("notes")) | not then ["notes: missing (use null when nothing deviates)"]
         elif $o.notes != null and ($o.notes | type) != "string" then ["notes: expected string or null"]
         else [] end),
        ((common + (extra[$sc] // {})) | to_entries[] | . as $e
          | if ($o | has($e.key)) | not then ["\($e.key): missing"]
            elif $o[$e.key] == null then
              (if $has_notes then [] else ["\($e.key): null without a non-empty notes"] end)
            elif ($o[$e.key] | ok($e.value)) then []
            else ["\($e.key): expected \(want($e.value)), got \($o[$e.key] | tojson)"] end)
      ) | .[] | $p + .
  end
JQ

# Validate $1 (file or -); $2 optional scenario. Echoes problems to stderr.
check() {
  local src="$1" want="${2:-}" msgs total
  if [[ "$src" == "-" ]]; then
    msgs="$(jq -R -r --arg want "$want" "$JQ_PROG" || true)"
    total="stdin"
  else
    [[ -f "$src" ]] || die "no such file: $src"
    msgs="$(jq -R -r --arg want "$want" "$JQ_PROG" "$src" || true)"
    total="$src"
  fi
  if [[ -n "$msgs" ]]; then
    printf '%s\n' "$msgs" >&2
    warn "$total: $(printf '%s\n' "$msgs" | wc -l | tr -d ' ') problem(s)"
    return 1
  fi
  return 0
}

self_test() {
  local good bad nulled
  good='{"key":"gpui","scenario":"db-load","schema":1,"first_frame_ms":120.5,"rss_bytes":100000,"cpu_percent":1.5,"window_ms":900.0,"frames":50,"frame_ms_p50":8.3,"frame_ms_p95":9.1,"frame_ms_p99":12.0,"frame_ms_max":20.0,"dropped_frames":0,"refresh_hz":120,"notes":null,"rows":100000,"query_done_ms":40.2,"rows_visible_ms":55.0}'
  bad='{"key":"gpui","scenario":"db-load","schema":2,"first_frame_ms":"fast","rss_bytes":1.5,"cpu_percent":null,"window_ms":900.0,"frames":50,"frame_ms_p50":8.3,"frame_ms_p95":9.1,"frame_ms_p99":12.0,"frame_ms_max":20.0,"dropped_frames":0,"notes":null,"rows":100000,"query_done_ms":40.2}'
  nulled="$(printf '%s' "$good" | jq -c '.cpu_percent = null | .notes = "not sampled"')"

  printf '%s\n' "$good" | check - db-load 2>/dev/null || die "self-test: good line was rejected"
  printf '%s\n' "$nulled" | check - 2>/dev/null || die "self-test: null with notes was rejected"
  local out
  out="$(printf '%s\n' "$good" | jq -c '.cpu_percent = null' | check - 2>&1)" &&
    die "self-test: null without notes was accepted"
  grep -q 'cpu_percent: null without' <<<"$out" || die "self-test: missing null/notes message"
  out="$(printf '%s\n' "$bad" | check - 2>&1)" && die "self-test: bad line was accepted"
  for want in 'schema: expected 1' 'first_frame_ms: expected number' 'rss_bytes: expected integer' \
    'cpu_percent: null without' 'refresh_hz: missing' 'rows_visible_ms: missing'; do
    grep -qF "$want" <<<"$out" || die "self-test: expected message not found: $want"
  done
  printf '%s\n' "$good" | check - scroll 2>/dev/null && die "self-test: scenario mismatch accepted"
  info "self-test passed"
}

require_jq

case "${1:-}" in
  -h | --help)
    usage
    exit 0
    ;;
  --self-test)
    self_test
    exit 0
    ;;
esac
if [[ $# -lt 1 || $# -gt 2 ]]; then
  usage >&2
  exit 2
fi
if [[ "$1" == "-" ]]; then
  input="$(cat)"
else
  [[ -f "$1" ]] || die "no such file: $1"
  input="$(cat "$1")"
fi
[[ "$input" =~ [^[:space:]] ]] || die "$1: no lines to check"
printf '%s\n' "$input" | check - "${2:-}"
