#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GIT_TERMINAL_PROMPT=0
if [[ "$CARGO_TARGET_DIR" != /* ]]; then
  export CARGO_TARGET_DIR="$PWD/$CARGO_TARGET_DIR"
fi
bin="$CARGO_TARGET_DIR/debug"

check_deadline() {
  nix-instantiate --eval --strict --argstr today "$(date -u +%F)" tools/check-dependencies.nix
}

check_features() {
  cargo test --locked -p myr --no-fail-fast
  cargo test --locked -p myr --no-fail-fast --no-default-features
  local core=(derive json5 kitty layout-config period-picker)
  local check=(cargo check --locked -p myr --all-targets)
  local mask bit enabled
  for ((mask=1; mask < 1 << ${#core[@]}; mask++)); do
    enabled=""
    for bit in "${!core[@]}"; do
      if ((mask & (1 << bit))); then
        enabled="${enabled:+$enabled,}${core[bit]}"
      fi
    done
    "${check[@]}" --no-default-features --features "$enabled"
  done
  for enabled in draw-2d draw-3d kitty-zlib draw-3d,kitty-zlib native-clipboard; do
    "${check[@]}" --no-default-features --features "$enabled"
  done
  "${check[@]}" --all-features
}

build_checks() {
  cargo build --locked -p myr-checks
}

build_ui() {
  cargo build --locked --workspace --all-features --bins --examples
}

terminal_cases() {
  local fixtures
  case " $* " in
    "  "|*" pointer "*|*" editors "*)
      fixtures=$(cargo test --locked -p myr --all-features --lib --test interaction --no-run --message-format=json |
        jq -sc 'map(select(.executable != null)) | INDEX(.target.name) | map_values(.executable)')
      MYR_POINTER_FIXTURE=$(jq -er .interaction <<< "$fixtures")
      MYR_HOST_FIXTURE=$(jq -er .myr <<< "$fixtures")
      export MYR_POINTER_FIXTURE MYR_HOST_FIXTURE
      ;;
  esac
  "$bin/myr-checks" terminal "$@"
}

syntax() {
  nvim --headless -u NONE -i NONE -n -l editors/neovim/tests/syntax.lua
}

lsp() {
  local check
  for check in lsp health; do
    nvim --headless -u NONE -i NONE -n -l "editors/neovim/tests/$check.lua" "$bin/myr-lsp"
  done
}

suite=${1:-}
if [[ $# -gt 0 ]]; then shift; fi
case "$suite" in
  rust)
    bash tools/test-check-title.sh
    check_deadline
    cargo fmt --all --check
    RUSTDOCFLAGS="-D warnings -D missing-docs" cargo doc --workspace --locked --lib --all-features --no-deps
    RUSTDOCFLAGS="-D warnings -D missing-docs" cargo doc --locked -p myr --no-default-features --no-deps
    cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
    cargo test --workspace --locked --all-features --no-fail-fast
    cargo test --locked -p myr --all-features --no-fail-fast --example layout --example starter --example directory --example showcase
    bash tools/ci.sh docs
    bash tools/ci.sh features
    ;;
  docs)
    rumdl check --no-config --no-cache --enable MD051,MD052,MD057 .
    build_checks
    "$bin/myr-checks" docs
    ;;
  features)
    check_features
    build_checks
    "$bin/myr-checks" consumers
    ;;
  terminal)
    build_ui
    "$bin/examples/palette_docs" --check
    syntax
    lsp
    "$bin/myr-checks" guides
    terminal_cases
    ;;
  ui) build_ui; terminal_cases "$@" ;;
  capture) build_ui; "$bin/myr-checks" capture "$@" ;;
  syntax) build_checks; syntax; terminal_cases neovim ;;
  lsp)
    cargo test --locked -p myr-lsp --test stdio
    cargo build --locked -p myr-lsp
    lsp
    ;;
  packages)
    system=$(nix eval --impure --raw --expr builtins.currentSystem)
    flags=(--no-link --print-out-paths --no-update-lock-file --no-write-lock-file --max-jobs 1 --cores 2)
    nix build "${flags[@]}" ".#checks.$system.tests" ".#checks.$system.packageContents"
    demos=$(nix build "${flags[@]}" .#myr-demos)
    build_checks
    "$bin/myr-checks" demos "$demos/bin"
    ;;
  stable)
    cargo test --locked --workspace --all-features --no-fail-fast
    ;;
  advisories)
    check_deadline
    cargo deny --locked --all-features check advisories
    ;;
  *)
    echo "Usage: bash tools/ci.sh {rust|terminal|packages|stable|advisories|docs|features|ui|capture|syntax|lsp}" >&2
    exit 2
    ;;
esac
