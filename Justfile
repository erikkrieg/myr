set positional-arguments

default:
    @just --list

check-commits:
    bash tools/check-title.sh audit HEAD

build:
    cargo build --locked --workspace --all-features --examples --bins

fmt:
    cargo fmt --all

check-features:
    bash tools/ci.sh features

check-docs:
    bash tools/ci.sh docs

test-examples:
    cargo test --locked -p myr --all-features --example layout --example starter --example directory --example showcase --no-fail-fast

check:
    bash tools/ci.sh rust
    bash tools/ci.sh terminal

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

test-ui *cases:
    @bash tools/ci.sh ui "$@"

test-syntax:
    @bash tools/ci.sh syntax

test-lsp:
    @bash tools/ci.sh lsp

capture directory *cases:
    @bash tools/ci.sh capture "$@"

dist-neovim destination revision="HEAD":
    @bash tools/export-neovim.sh "$@"

measure:
    @"${CARGO_TARGET_DIR:-target}/debug/myr-checks" measure

build-measure:
    cargo build --locked -p myr --all-features --example measure --example layout
    cargo build --locked -p myr-checks

bench *args:
    @cargo bench --quiet --locked -p myr --features layout-config,kitty-zlib --bench framework -- "$@"

bench-memory:
    @cargo bench --quiet --locked -p myr --bench memory

bench-terminal:
    @cargo build --quiet --locked --release -p myr --features layout-config --example directory --example layout
    @cargo run --quiet --locked --release -p myr-checks -- bench-terminal

# Refresh only values and swatches; explanatory reference text stays authored.
docs-palettes:
    cargo run --quiet --locked -p myr-layout --example palette_docs

check-palettes:
    cargo run --quiet --locked -p myr-layout --example palette_docs -- --check
