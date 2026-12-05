#!/usr/bin/env bash
# Startup capture only, in a private display and fresh XDG directories.
set -euo pipefail
task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 0 ]]; then
  echo "Usage: npm run test:desktop (captures the existing release binary)" >&2
  exit 2
fi
task_binary="$task_root/target/release/basalto"
if [[ ! -x "$task_binary" ]]; then
  echo "Build the desktop release first: npm run desktop:build" >&2
  exit 1
fi
for task_command in timeout xvfb-run Xvfb xauth import xwininfo sha256sum; do
  if ! command -v "$task_command" >/dev/null; then
    echo "Desktop capture prerequisite missing: $task_command" >&2
    exit 1
  fi
done
task_evidence=$(mktemp -d "${TMPDIR:-/tmp}/basalto-desktop-smoke-XXXXXX")
printf 'Retained desktop evidence: %s\n' "$task_evidence"
sha256sum "$task_binary" > "$task_evidence/binary.sha256"
ulimit -c 0
timeout 25s xvfb-run -a env -u WAYLAND_DISPLAY GDK_BACKEND=x11 bash -c '
  set -euo pipefail
  task_binary=$1
  task_evidence=$2
  export XDG_DATA_HOME="$task_evidence/data"
  export XDG_CONFIG_HOME="$task_evidence/config"
  export XDG_CACHE_HOME="$task_evidence/cache"
  "$task_binary" > "$task_evidence/stdout.log" 2> "$task_evidence/stderr.log" &
  task_pid=$!
  cleanup() {
    kill "$task_pid" 2>/dev/null || true
    wait "$task_pid" 2>/dev/null || true
  }
  trap cleanup EXIT
  trap "exit 130" INT
  trap "exit 143" TERM
  sleep 4
  kill -0 "$task_pid"
  xwininfo -root -tree > "$task_evidence/windows.txt"
  grep -q '\''"Basalto"'\'' "$task_evidence/windows.txt"
  import -window root "$task_evidence/desktop.png"
' bash "$task_binary" "$task_evidence"
echo "Desktop window captured. Inspect desktop.png and stderr.log; this is not an interactive workflow test."
