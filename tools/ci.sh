#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 PYTHONDONTWRITEBYTECODE=1
export MYR_TEST_PYTHON="$(command -v python3)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export GIT_TERMINAL_PROMPT=0
unset PYTHONOPTIMIZE
bin="$CARGO_TARGET_DIR/debug"

rustc -vV
cargo -V
python3 -V

case "${1:-}" in
  rust)
    python3 -I -B tools/check_dependencies.py
    python3 -B -m unittest discover -s tools -p 'test_*.py'
    cargo fmt --all --check
    RUSTDOCFLAGS="-D warnings -D missing-docs" cargo doc --workspace --locked --lib --all-features --no-deps
    RUSTDOCFLAGS="-D warnings -D missing-docs" cargo doc --locked -p myr --no-default-features --no-deps
    cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
    cargo test --workspace --locked --all-features --no-fail-fast
    python3 -I -B tools/check_docs.py --rust
    cargo test --locked -p myr --all-features --no-fail-fast --example layout --example starter --example showcase
    python3 -B tools/check_features.py matrix
    python3 -B tools/check_features.py consumer
    python3 -B tools/check_features.py macro-consumer
    ;;
  terminal)
    python3 -B -m unittest discover -s test_support
    cargo build --locked --workspace --all-features --examples --bins
    "$bin/examples/palette_docs" --check
    nvim --headless -u NONE -i NONE -n -l editors/neovim/tests/syntax.lua
    python3 -B editors/neovim/tests/terminal.py
    python3 -B tests/lsp.py "$bin/myr-lsp"
    for check in lsp health; do
      nvim --headless -u NONE -i NONE -n -l "editors/neovim/tests/$check.lua" "$bin/myr-lsp"
    done
    python3 -B tools/check_quickstart.py --terminal
    python3 -B tools/check_guide_examples.py
    python3 -B tools/capture_docs.py --binary-dir "$bin/examples"
    python3 -B tools/check_terminal.py --examples "$bin/examples"
    ;;
  packages)
    system=$(nix eval --impure --raw --expr builtins.currentSystem)
    flags=(--no-link --print-out-paths --no-update-lock-file --no-write-lock-file --max-jobs 1 --cores 2)
    nix build "${flags[@]}" ".#checks.$system.tests" ".#checks.$system.packageContents"
    demos=$(nix build "${flags[@]}" .#myr-demos)
    python3 -B tools/check_demos.py --binary-dir "$demos/bin"
    ;;
  stable)
    cargo test --locked --workspace --all-features --no-fail-fast
    ;;
  advisories)
    python3 -I -B tools/check_dependencies.py
    cargo deny --locked --all-features check advisories
    ;;
  *)
    echo "Usage: bash tools/ci.sh {rust|terminal|packages|stable|advisories}" >&2
    exit 2
    ;;
esac
