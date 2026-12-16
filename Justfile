set positional-arguments

default:
    @just --list

check-commits:
    python3 -I -B tools/check_subject.py audit . --tip HEAD

build:
    cargo build --locked --workspace --all-features --examples --bins

fmt:
    cargo fmt --all

check-features:
    python3 -B tools/check_features.py matrix
    python3 -B tools/check_features.py consumer

test-examples:
    cargo test --locked -p myr --all-features --example layout --example starter --example showcase --no-fail-fast

check:
    python3 -I -B tools/check_dependencies.py
    cargo fmt --all --check
    RUSTDOCFLAGS="-D warnings -D missing-docs" cargo doc --workspace --locked --lib --all-features --no-deps
    RUSTDOCFLAGS="-D warnings -D missing-docs" cargo doc --locked -p myr --no-default-features --no-deps
    python3 -I -B tools/check_docs.py --rust
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    just check-features
    cargo test --locked --workspace --all-features
    just test-examples
    just build
    target/debug/examples/palette_docs --check
    just test-syntax
    just test-lsp
    python3 -B -m unittest discover -s tools -p 'test_*.py'
    python3 -B -m unittest discover -s test_support
    python3 -B tools/check_terminal.py

ui-layout *args:
    @cargo run --quiet --locked -p myr --all-features --example layout -- "$@"

ui-showcase *args:
    @cargo run --quiet --locked -p myr --all-features --example showcase -- "$@"

ui-playground *args:
    @cargo run --quiet --locked -p myr --all-features --example playground -- "$@"

ui-background *args:
    @cargo run --quiet --locked -p myr --all-features --example background -- "$@"

ui-shared-data *args:
    @cargo run --quiet --locked -p myr --all-features --example shared-data -- "$@"

test-ui-shared-data *args:
    @python3 -B crates/myr/tests/shared_data_pty.py --build "$@"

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
    nvim --headless -u NONE -i NONE -n -l editors/neovim/tests/health.lua target/debug/myr-lsp

# Export only committed editor runtime files; no Rust build is needed.
dist-neovim destination:
    python3 -B tools/distribute.py neovim {{quote(destination)}} --archive

review-neovim mirror revision="HEAD":
    python3 -B tools/distribute.py publish-neovim --mirror {{quote(mirror)}} --revision {{quote(revision)}} --dry-run

# Bounded synthetic measurements; reuse already-built examples.
measure:
    python3 -B tools/measure.py

build-measure:
    cargo build --locked -p myr --all-features --example measure --example layout

# Refresh only values and swatches; explanatory reference text stays authored.
docs-palettes:
    cargo run --quiet --locked -p myr-layout --example palette_docs

check-palettes:
    cargo run --quiet --locked -p myr-layout --example palette_docs -- --check
