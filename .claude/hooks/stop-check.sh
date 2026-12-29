#!/usr/bin/env bash
# Stop hook: run the fast static checks before Claude ends a turn that left uncommitted changes.
# Exit 2 sends the output back to Claude; any other non-zero code would let it finish.
set -uo pipefail

# One retry per turn: a failure in another agent's files must not trap this session.
[ "$(jq -r '.stop_hook_active // false')" = "true" ] && exit 0

cd "$CLAUDE_PROJECT_DIR" || exit 0
[ -n "$(git status --porcelain)" ] || exit 0

if ! out="$(make check-static 2>&1)"; then
  {
    echo "make check-static failed. Fix it if your changes caused it; if the files belong to another agent, leave them and tell the user."
    tail -n 40 <<<"$out"
  } >&2
  exit 2
fi
