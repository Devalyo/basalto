#!/usr/bin/env bash
# Repeatable offline quality gate. Never launches games or changes normal app data.
set -euo pipefail
task_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$task_root"
if [[ $# -ne 0 ]]; then
  echo "Usage: npm run validate (offline checks; dependencies must be installed)" >&2
  exit 2
fi
source scripts/common.sh
basalto_use_toolchain "$task_root"
if ! command -v cargo >/dev/null || [[ ! -x node_modules/.bin/vitest || ! -x node_modules/.bin/tsc || ! -x node_modules/.bin/vite ]]; then
  echo "Install the Rust toolchain and run npm ci before validation. npm run doctor checks prerequisites." >&2
  exit 1
fi
npm run test:scripts
npm run licenses -- --check
npm run check
npm run build
cargo fmt --all -- --check
cargo clippy --workspace --locked --offline --all-targets -- -D warnings
cargo test --workspace --locked --offline
echo "Quality checks passed. Desktop rendering, package installation and real game integration are separate checks."
