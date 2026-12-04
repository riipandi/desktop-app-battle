#!/usr/bin/env bash
# Record the machine and toolchain a benchmark run was made on.
set -euo pipefail

# shellcheck source=scripts/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

usage() {
  cat <<USAGE
Usage: $SCRIPT_NAME <out.txt>

Write machine and toolchain details to <out.txt>:
  sw_vers (macOS), uname -m, rustc -V, cargo -V, CPU brand and core counts,
  RAM, power source, display sleep and low power mode, tool versions.

rustc and cargo are queried from the repository root so rust-toolchain.toml
applies. A warning is printed when the machine is not on AC power.

Options:
  -h, --help   Show this help
USAGE
}

POS=()
for arg in "$@"; do
  case "$arg" in
    -h | --help)
      usage
      exit 0
      ;;
    -*) die "unknown option: $arg (see --help)" ;;
    *) POS+=("$arg") ;;
  esac
done
if [[ ${#POS[@]} -ne 1 ]]; then
  usage >&2
  exit 2
fi
OUT="${POS[0]}"

require_tool rustc "Install the Rust toolchain with rustup."
require_tool cargo "Install the Rust toolchain with rustup."

mkdir -p "$(dirname "$OUT")"
cd "$ROOT"

section() { printf '\n[%s]\n' "$1"; }

# sysctl_val <name>; prints "unknown" if unavailable
sysctl_val() {
  sysctl -n "$1" 2>/dev/null || echo "unknown"
}

tool_version() {
  if command -v "$1" >/dev/null 2>&1; then
    "$@" 2>&1 | head -n1
  else
    echo "not installed"
  fi
}

POWER_SOURCE="unknown"

collect() {
  section "run"
  echo "date_utc: $(iso_now)"
  echo "date_local: $(date '+%Y-%m-%d %H:%M:%S %z')"

  section "os"
  if is_darwin; then
    sw_vers
  elif [[ -r /etc/os-release ]]; then
    cat /etc/os-release
  fi
  echo "kernel: $(uname -sr)"
  echo "arch: $(uname -m)"

  section "toolchain"
  echo "rustc: $(rustc -V)"
  echo "cargo: $(cargo -V)"
  echo "hyperfine: $(tool_version hyperfine --version)"
  echo "jq: $(tool_version jq --version)"
  echo "sqlite3: $(tool_version sqlite3 --version)"

  section "cpu"
  if is_darwin; then
    echo "brand: $(sysctl_val machdep.cpu.brand_string)"
    echo "logical_cores: $(sysctl_val hw.logicalcpu)"
    echo "physical_cores: $(sysctl_val hw.physicalcpu)"
    echo "performance_cores: $(sysctl_val hw.perflevel0.physicalcpu)"
    echo "efficiency_cores: $(sysctl_val hw.perflevel1.physicalcpu)"
  else
    echo "brand: $(awk -F': ' '/model name/ {print $2; exit}' /proc/cpuinfo 2>/dev/null || echo unknown)"
    echo "logical_cores: $(getconf _NPROCESSORS_ONLN 2>/dev/null || echo unknown)"
  fi

  section "memory"
  if is_darwin; then
    mem_bytes="$(sysctl_val hw.memsize)"
  else
    mem_bytes="$(awk '/MemTotal/ {print $2 * 1024}' /proc/meminfo 2>/dev/null || echo unknown)"
  fi
  echo "ram_bytes: $mem_bytes"
  if [[ "$mem_bytes" =~ ^[0-9]+$ ]]; then
    echo "ram_gib: $((mem_bytes / 1024 / 1024 / 1024))"
  fi

  section "power"
  if command -v pmset >/dev/null 2>&1; then
    POWER_SOURCE="$(pmset -g batt | sed -n "1s/.*'\(.*\)'.*/\1/p")"
    POWER_SOURCE="${POWER_SOURCE:-unknown}"
    echo "power_source: $POWER_SOURCE"
    pmset -g batt | tail -n +2 | sed 's/^[[:space:]]*/battery: /'
    pmset -g | grep -E '^[[:space:]]*(displaysleep|sleep|lowpowermode|powermode)[[:space:]]' |
      sed 's/^[[:space:]]*//; s/[[:space:]]\{1,\}/: /' || true
  else
    echo "power_source: unknown (pmset not available)"
  fi
}

collect >"$OUT"
info "wrote $OUT"

if [[ "$POWER_SOURCE" != "AC Power" ]]; then
  warn "power source is '$POWER_SOURCE', not 'AC Power'; plug in before measuring"
fi
