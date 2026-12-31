#!/usr/bin/env bash
# Verify that every app's copy of a shared file matches shared/ by SHA-256.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME

Compare each file in shared/ (term_input.rs, app_log.rs, launch_events.rs, scatter_view.rs, workload.rs, swipe.rs) with its copies in apps/*/src/
by SHA-256. Prints one line per copy ("ok" or "DIFFERS") and exits 1 if any copy differs.
With no copies it prints "no copies yet" and exits 0.

Options:
  -h, --help    Show this help
USAGE
}

case "${1:-}" in
  -h | --help)
    usage
    exit 0
    ;;
  "") ;;
  *)
    usage >&2
    exit 2
    ;;
esac

if command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
elif command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  die "need shasum or sha256sum"
fi

shared_files=(term_input.rs app_log.rs launch_events.rs scatter_view.rs workload.rs swipe.rs)
status=0
found=0

for name in "${shared_files[@]}"; do
  src="$ROOT/shared/$name"
  [[ -f "$src" ]] || die "missing $src"
  want="$(sha256 "$src")"
  for copy in "$ROOT"/apps/*/src/"$name"; do
    [[ -f "$copy" ]] || continue
    found=1
    rel="${copy#"$ROOT"/}"
    if [[ "$(sha256 "$copy")" == "$want" ]]; then
      info "ok       $rel"
    else
      warn "DIFFERS  $rel (copy it again from shared/$name)"
      status=1
    fi
  done
done

((found)) || info "no copies yet"
exit "$status"
