set positional-arguments

default:
    @just --list

build:
    cargo build --locked --workspace --all-features --examples --bins

fmt:
    cargo fmt --all

check:
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo check --locked -p myr --no-default-features
    cargo test --locked --workspace --all-features
    just build
    just test-syntax
    just test-lsp
    python3 -B -m unittest discover -s test_support
    python3 -B crates/myr/tests/playground_pty.py
    python3 -B crates/myr/tests/background_pty.py
    python3 -B crates/myr/tests/layout_pty.py

ui-layout *args:
    @cargo run --quiet --locked -p myr --all-features --example layout -- "$@"

ui-playground *args:
    @cargo run --quiet --locked -p myr --all-features --example playground -- "$@"

ui-background *args:
    @cargo run --quiet --locked -p myr --all-features --example background -- "$@"

test-ui-layout *args:
    @python3 -B crates/myr/tests/layout_pty.py --build "$@"

test-ui-playground *args:
    @python3 -B crates/myr/tests/playground_pty.py --build "$@"

test-ui-background *args:
    @python3 -B crates/myr/tests/background_pty.py --build "$@"

test-syntax *args:
    @nvim --headless -u NONE -i NONE -n -l editors/neovim/tests/syntax.lua
    @python3 -B editors/neovim/tests/terminal.py "$@"

test-lsp:
    python3 -B tests/lsp.py target/debug/myr-lsp
    nvim --headless -u NONE -i NONE -n -l editors/neovim/tests/lsp.lua target/debug/myr-lsp
