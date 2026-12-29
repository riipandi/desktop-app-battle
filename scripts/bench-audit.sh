#!/usr/bin/env bash
# Supply-chain and unsafe-code audit of one bench app.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

DENY_CONFIG="${DENY_CONFIG:-$ROOT/deny.toml}"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME [--skip-geiger] <key>

Audit apps/<key>-bench (uses its Cargo.lock; no build needed):
  cargo audit --json             RustSec advisories (vulnerabilities, unmaintained, unsound, yanked)
  cargo deny check               advisories, licenses, bans, sources, with the shared deny.toml
  cargo geiger                   unsafe usage in the crate and its dependencies (optional)
  cargo tree | sort -u | wc -l   crate count (same command as bench-size.sh), plus Cargo.lock packages

Output: results/<date>/<key>-audit.json with flat summary counts at the top level
(vulnerabilities, unmaintained, unsound, yanked, license_violations, unsafe_*) and the
details below them. Raw tool output is kept next to it:
  <key>-audit.cargo-audit.json, <key>-audit.cargo-deny.jsonl, <key>-audit.cargo-geiger.json

cargo audit and cargo deny need network access to fetch the RustSec advisory database.
Exit status is 0 when the audit ran, even if it found problems; the counts are the
result. cargo-geiger is skipped with a warning when it is not installed.

Options:
  --skip-geiger   Do not run cargo geiger (it is slow on large dependency trees)
  -h, --help      Show this help

Environment:
  RESULTS_DIR     Output directory (default: results/<YYYY-MM-DD>)
  DENY_CONFIG     cargo-deny config (default: deny.toml at the repository root)

Missing tools: run 'make prepare' (installs cargo-audit, cargo-deny, cargo-geiger).
USAGE
}

SKIP_GEIGER=0
POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    --skip-geiger) SKIP_GEIGER=1 ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 1 ]]; then
  usage >&2
  exit 2
fi
KEY="${POS[0]}"

require_jq
require_tool cargo "Install the Rust toolchain with rustup."
require_tool cargo-audit "Run 'make prepare' (or: cargo binstall cargo-audit / cargo install cargo-audit --locked)."
require_tool cargo-deny "Run 'make prepare' (or: cargo binstall cargo-deny / cargo install cargo-deny --locked)."
require_app_dir "$KEY"
DIR="$(app_dir "$KEY")"
[[ -f "$DIR/Cargo.lock" ]] || die "$DIR/Cargo.lock not found (run cargo generate-lockfile or build the app once)"
[[ -f "$DENY_CONFIG" ]] || die "deny config not found: $DENY_CONFIG"

HAVE_GEIGER=0
if [[ $SKIP_GEIGER -eq 0 ]]; then
  if command -v cargo-geiger >/dev/null 2>&1; then
    HAVE_GEIGER=1
  else
    warn "cargo-geiger is not installed; skipping unsafe counts (run 'make prepare')"
  fi
fi

ensure_results_dir
OUT="$RESULTS_DIR/$KEY-audit.json"
RAW_AUDIT="$RESULTS_DIR/$KEY-audit.cargo-audit.json"
RAW_DENY="$RESULTS_DIR/$KEY-audit.cargo-deny.jsonl"
RAW_GEIGER="$RESULTS_DIR/$KEY-audit.cargo-geiger.json"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/bench-audit.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

# ---- crate count -------------------------------------------------------------
info "$KEY: counting crates"
CRATE_COUNT="$(cd "$DIR" && cargo tree --prefix none -e normal | sort -u | wc -l | tr -d '[:space:]')"
[[ "$CRATE_COUNT" =~ ^[0-9]+$ && "$CRATE_COUNT" -gt 0 ]] || die "could not count crates with cargo tree"
LOCK_PACKAGES="$(grep -c '^\[\[package\]\]' "$DIR/Cargo.lock" || true)"

# ---- cargo audit -------------------------------------------------------------
info "$KEY: cargo audit"
AUDIT_RC=0
(cd "$DIR" && cargo audit --json >"$RAW_AUDIT" 2>"$WORK/audit.err") || AUDIT_RC=$?
# Exit status 1 means "vulnerabilities found"; anything else without JSON is a tool failure.
if ! jq -e 'type == "object" and has("vulnerabilities")' "$RAW_AUDIT" >/dev/null 2>&1; then
  die "cargo audit failed (exit $AUDIT_RC): $(tail -n 5 "$WORK/audit.err" | tr '\n' ' ')"
fi

AUDIT_JSON="$(jq -c '
  def pkgs(kind): [(.warnings[kind] // [])[] | {id: .advisory.id, package: .package.name, version: .package.version, kind: kind}];
  {
    vulnerabilities: (.vulnerabilities.count // 0),
    unmaintained: ((.warnings.unmaintained // []) | length),
    unsound: ((.warnings.unsound // []) | length),
    yanked: ((.warnings.yanked // []) | length),
    advisory_db: {advisory_count: .database["advisory-count"], last_commit: .database["last-commit"],
                  last_updated: .database["last-updated"]},
    lockfile_dependency_count: .lockfile["dependency-count"],
    vulnerability_list: [(.vulnerabilities.list // [])[] | {id: .advisory.id, package: .package.name, version: .package.version, title: .advisory.title}],
    warning_list: (pkgs("unmaintained") + pkgs("unsound") + pkgs("yanked"))
  }' "$RAW_AUDIT")"

# ---- cargo deny --------------------------------------------------------------
info "$KEY: cargo deny check ($(basename "$DENY_CONFIG"))"
DENY_RC=0
(cd "$DIR" && cargo deny --format json --manifest-path "$PWD/Cargo.toml" --config "$DENY_CONFIG" check \
  >"$WORK/deny.stdout" 2>"$WORK/deny.stderr") || DENY_RC=$?
# Diagnostics are JSON lines on stderr; keep only the JSON objects.
jq -cR 'fromjson? | select(type == "object")' "$WORK/deny.stderr" >"$RAW_DENY" || true
if ! jq -e -s 'any(.[]; .type == "summary")' "$RAW_DENY" >/dev/null 2>&1; then
  die "cargo deny produced no summary (exit $DENY_RC): $(grep -v '^{' "$WORK/deny.stderr" | tail -n 5 | tr '\n' ' ')"
fi

DENY_JSON="$(jq -s -c --argjson rc "$DENY_RC" --arg cfg "${DENY_CONFIG#"$ROOT"/}" '
  [.[] | select(.type == "diagnostic") | .fields] as $d
  | ([.[] | select(.type == "summary") | .fields] | last) as $s
  | def n(f): [$d[] | select(f)] | length;
    def err: .severity == "error";
  {
    config: $cfg,
    exit_code: $rc,
    vulnerabilities: n(.code == "vulnerability"),
    unmaintained: n(.code == "unmaintained"),
    unsound: n(.code == "unsound"),
    yanked: n(.code == "yanked"),
    license_violations: n((.code == "rejected" or .code == "unlicensed") and err),
    banned_crates: n(.code == "banned"),
    duplicate_versions: n(.code == "duplicate"),
    source_violations: ($s.sources.errors // 0),
    source_warnings: (($s.sources.warnings // 0) - n(.code | startswith("unmatched"))),
    summary: $s,
    license_violation_list: [$d[] | select((.code == "rejected" or .code == "unlicensed") and err) | .message]
  }' "$RAW_DENY")"

# ---- cargo geiger ------------------------------------------------------------
GEIGER_JSON='{"skipped":true,"reason":"cargo-geiger not installed or --skip-geiger given"}'
if [[ $HAVE_GEIGER -eq 1 ]]; then
  info "$KEY: cargo geiger (this can take a few minutes)"
  GEIGER_RC=0
  (cd "$DIR" && cargo geiger --output-format Json --manifest-path "$PWD/Cargo.toml" \
    >"$RAW_GEIGER" 2>"$WORK/geiger.err") || GEIGER_RC=$?
  # geiger writes absolute paths; keep the home folder out of the committed file.
  sed "s|$HOME|~|g" "$RAW_GEIGER" >"$WORK/geiger.json" && cp "$WORK/geiger.json" "$RAW_GEIGER"
  if jq -e 'type == "object" and has("packages")' "$RAW_GEIGER" >/dev/null 2>&1; then
    # "used" counts code the build actually reaches; "unused" is the rest of the scanned files.
    GEIGER_JSON="$(jq -c --argjson rc "$GEIGER_RC" '
      def total(u): [.packages[] | .unsafety[u] // {} | to_entries[] | .value.unsafe_ // 0] | add // 0;
      def used_of(p): [p.unsafety.used // {} | to_entries[] | .value.unsafe_ // 0] | add // 0;
      {
        skipped: false,
        exit_code: $rc,
        packages: (.packages | length),
        unsafe_used: total("used"),
        unsafe_unused: total("unused"),
        packages_with_unsafe_used: ([.packages[] | select(used_of(.) > 0)] | length),
        packages_forbidding_unsafe: ([.packages[] | select(.unsafety.forbids_unsafe == true)] | length),
        top_packages_by_unsafe_used:
          ([.packages[] | {name: .package.id.name, version: .package.id.version, unsafe_used: used_of(.)}]
           | sort_by(-.unsafe_used) | .[0:10])
      }' "$RAW_GEIGER")"
  else
    warn "cargo geiger produced no JSON (exit $GEIGER_RC): $(tail -n 3 "$WORK/geiger.err" | tr '\n' ' ')"
    GEIGER_JSON="$(jq -cn --argjson rc "$GEIGER_RC" '{skipped: true, reason: "cargo geiger failed", exit_code: $rc}')"
  fi
fi

# ---- combine -----------------------------------------------------------------
tool_version() {
  "$@" 2>/dev/null | head -n 1 | tr -d '\n' || true
}
VER_AUDIT="$(tool_version cargo audit --version)"
VER_DENY="$(tool_version cargo deny --version)"
VER_GEIGER="null"
if command -v cargo-geiger >/dev/null 2>&1; then
  VER_GEIGER="$(jq -Rn --arg v "$(tool_version cargo geiger --version)" '$v')"
fi

jq -n \
  --arg key "$KEY" \
  --arg date "$(date +%F)" \
  --arg timestamp "$(iso_now)" \
  --arg rustc "$(rustc -V)" \
  --arg v_audit "$VER_AUDIT" \
  --arg v_deny "$VER_DENY" \
  --argjson v_geiger "$VER_GEIGER" \
  --argjson crate_count "$CRATE_COUNT" \
  --argjson lock_packages "$LOCK_PACKAGES" \
  --argjson audit "$AUDIT_JSON" \
  --argjson deny "$DENY_JSON" \
  --argjson geiger "$GEIGER_JSON" \
  '{
    key: $key, date: $date, timestamp: $timestamp, rustc: $rustc,
    crate_count: $crate_count,
    crate_count_command: "cargo tree --prefix none -e normal | sort -u | wc -l",
    lockfile_packages: $lock_packages,
    vulnerabilities: $audit.vulnerabilities,
    unmaintained: $audit.unmaintained,
    unsound: $audit.unsound,
    yanked: $audit.yanked,
    license_violations: $deny.license_violations,
    duplicate_versions: $deny.duplicate_versions,
    source_violations: $deny.source_violations,
    unsafe_used: ($geiger.unsafe_used // null),
    unsafe_unused: ($geiger.unsafe_unused // null),
    packages_with_unsafe_used: ($geiger.packages_with_unsafe_used // null),
    tools: {cargo_audit: $v_audit, cargo_deny: $v_deny, cargo_geiger: $v_geiger},
    notes: [
      "vulnerabilities/unmaintained/unsound/yanked come from cargo audit (whole Cargo.lock, all platforms); cargo deny counts are under deny and are filtered to the targets in deny.toml",
      "unsafe_used counts unsafe functions, expressions, impls, traits and methods in code the build reaches (cargo geiger); null when geiger did not run"
    ],
    audit: $audit,
    deny: $deny,
    geiger: $geiger
  }' >"$OUT"

info "$KEY: crates=$CRATE_COUNT vulnerabilities=$(jq .vulnerabilities "$OUT") unmaintained=$(jq .unmaintained "$OUT") unsound=$(jq .unsound "$OUT") license_violations=$(jq .license_violations "$OUT") unsafe_used=$(jq -r '.unsafe_used // "n/a"' "$OUT")"
info "wrote $OUT"
