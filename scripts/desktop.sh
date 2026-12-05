#!/usr/bin/env bash
set -euo pipefail
task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
source "$task_root/scripts/common.sh"
task_mode=${1:-help}
if [[ $# -gt 0 ]]; then shift; fi
if [[ "$task_mode" == help || "${1:-}" == --help || "${1:-}" == -h ]]; then
  echo "npm start                 Desktop development (local Rust selected automatically)"
  echo "npm run desktop:build     Build Debian and RPM packages"
  echo "npm run desktop:run       Run the existing release binary without rebuilding"
  echo "npm run doctor            Read-only prerequisite checks"
  echo "npm run dev               Browser-only preview; native operations unavailable"
  exit 0
fi
case "$task_mode" in dev|build|run) ;; *) echo "Unknown desktop mode: $task_mode" >&2; exit 2 ;; esac
cd "$task_root"
if [[ "$task_mode" == run ]]; then
  task_binary="$task_root/target/release/basalto"
  if [[ ! -x "$task_binary" ]]; then
    echo "No release binary. Run npm run desktop:build first, or npm start for development." >&2
    exit 1
  fi
  echo "Starting existing release binary (not rebuilt). Your normal Basalto catalog will be used."
  exec "$task_binary" "$@"
fi
basalto_use_toolchain "$task_root"
bash "$task_root/scripts/doctor.sh" --required
if [[ "$task_mode" == dev ]]; then
  exec "$task_root/node_modules/.bin/tauri" dev "$@"
fi
exec "$task_root/node_modules/.bin/tauri" build --bundles deb,rpm "$@"
