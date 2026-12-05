#!/usr/bin/env bash
set -euo pipefail
task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
source "$task_root/scripts/common.sh"
cd "$task_root"
if [[ $# -gt 1 || ( $# -eq 1 && "$1" != --required ) ]]; then
  echo "Usage: npm run doctor (read-only desktop-development prerequisite checks)" >&2
  exit 2
fi
basalto_use_toolchain "$task_root"
task_failures=0
check() {
  local task_label=$1
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'OK    %s\n' "$task_label"
  else
    printf 'MISSING  %s\n' "$task_label"
    task_failures=$((task_failures + 1))
  fi
}
echo "Basalto desktop-development prerequisites (no installation or downloads)"
check 'Linux host' test "$(uname -s)" = Linux
check 'Node.js >=22.12' node -e 'const [a,b]=process.versions.node.split(".").map(Number);process.exit(a>22||(a===22&&b>=12)?0:1)'
check 'npm' npm --version
check 'Rust compiler (installed toolchain)' rustc --version
check 'Cargo (installed toolchain)' cargo --version
check 'C compiler' cc --version
check 'Frontend dependencies (run npm ci if missing)' basalto_has_frontend "$task_root"
check 'GTK 3 development files' pkg-config --exists 'gtk+-3.0 >= 3.24'
check 'WebKitGTK 4.1 development files' pkg-config --exists 'webkit2gtk-4.1 >= 2.40'
check 'OpenSSL development files' pkg-config --exists openssl
if [[ -z "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" ]]; then
  echo "NOTE  No graphical display is advertised. Builds work headlessly; desktop startup needs a session."
else
  echo "NOTE  A display is advertised; connection/rendering have not been tested."
fi
if [[ "${1:-}" != --required ]]; then
  for task_command in vkcube vulkaninfo gamescope xvfb-run import; do
    if command -v "$task_command" >/dev/null; then
      printf 'OPTIONAL  %s: found\n' "$task_command"
    else
      printf 'OPTIONAL  %s: not found (does not prevent starting Basalto)\n' "$task_command"
    fi
  done
  if [[ -f "$task_root/.tooling/vkbasalt-test/layers/vkBasalt.json" ]]; then
    echo "NOTE  Workspace-only vkBasalt test manifest exists; it is not enabled automatically."
  fi
fi
if (( task_failures )); then
  printf '\n%d required check(s) failed. See docs/RUNNING.md for setup and distro dependencies.\n' "$task_failures" >&2
  exit 1
fi
echo "Required development checks passed. This is not a backend runtime or full linker test."
