#!/usr/bin/env bash
# Shared helpers; sourcing this file does not change directories or install tools.
basalto_use_toolchain() {
  local task_root=$1
  # Respect an explicitly configured environment. Never mix one local home
  # with one user-supplied home.
  if [[ -z "${CARGO_HOME:-}" && -z "${RUSTUP_HOME:-}" &&
        -x "$task_root/.tooling/cargo/bin/cargo" &&
        -d "$task_root/.tooling/rustup/toolchains" ]]; then
    export CARGO_HOME="$task_root/.tooling/cargo"
    export RUSTUP_HOME="$task_root/.tooling/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
  elif [[ -n "${CARGO_HOME:-}" && -x "$CARGO_HOME/bin/cargo" ]]; then
    export PATH="$CARGO_HOME/bin:$PATH"
  fi
  # A preflight must not trigger an implicit Rust installation.
  export RUSTUP_AUTO_INSTALL=0
}

basalto_has_frontend() {
  [[ -x "$1/node_modules/.bin/tauri" && -x "$1/node_modules/.bin/vite" &&
     -x "$1/node_modules/.bin/tsc" ]]
}
