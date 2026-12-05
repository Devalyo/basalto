#!/usr/bin/env bash
# Optional graphics integration check. No downloads or system installation.
set -euo pipefail

task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$task_root"

task_usage() {
  echo "Usage: npm run test:native -- [--headless [--capture]] [--managed-backend] [--starter-preset=<id>]" >&2
  echo "  <id>: an included preset template; lowercase letters, digits and hyphens." >&2
  exit 2
}
task_headless=false
task_capture=false
task_example_arguments=()
for task_argument in "$@"; do
  case "$task_argument" in
    --headless) task_headless=true ;;
    --capture) task_capture=true ;;
    --managed-backend) task_example_arguments+=("$task_argument") ;;
    # Any well-formed id is passed on; the harness knows the templates and
    # refuses an unknown one.
    --starter-preset=*)
      if [[ ! "${task_argument#--starter-preset=}" =~ ^[a-z0-9-]+$ ]]; then
        task_usage
      fi
      task_example_arguments+=("$task_argument") ;;
    *) task_usage ;;
  esac
done
if $task_capture && ! $task_headless; then
  echo "Capture requires --headless so only a private test display is photographed." >&2
  exit 2
fi
source "$task_root/scripts/common.sh"
basalto_use_toolchain "$task_root"
for task_command in cargo vkcube; do
  if ! command -v "$task_command" >/dev/null; then
    echo "Missing prerequisite: $task_command. See docs/evidence/NATIVE_SMOKE_TEST.md." >&2
    exit 1
  fi
done
task_runner=()
if $task_headless; then
  for task_command in xvfb-run Xvfb xauth; do
    if ! command -v "$task_command" >/dev/null; then
      echo "Headless prerequisite missing: $task_command." >&2
      exit 1
    fi
  done
  task_runner=(xvfb-run -a env -u WAYLAND_DISPLAY)
fi
if $task_capture; then
  if ! command -v import >/dev/null; then
    echo "Capture requires ImageMagick's import command." >&2
    exit 1
  fi
  task_example_arguments+=(--capture-private-display)
fi
# Keep accidental driver/backend crashes from depositing large core dumps.
ulimit -c 0
exec "${task_runner[@]}" cargo run --manifest-path crates/basalto-core/Cargo.toml \
  --locked --offline --example vkbasalt_smoke -- "${task_example_arguments[@]}"
