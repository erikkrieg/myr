# Verify standalone Myr tools

Use this procedure for a reviewed build of `myr-config`, `myr-lsp` and the
Neovim runtime. It produces local archives and an inventory. Deciding which
builds to distribute is a separate [release decision](releases.md).
Include the extracted contents in the [private candidate review](ci.md#review-an-exact-candidate-privately).

## Build from a clean revision

Start in a fresh checkout on the target machine. Use the pinned Rust toolchain,
Python 3.11 or later and Bash. For a release, use a dedicated builder without
other Rust flags. Use a new directory outside the checkout for the results.

```bash
set -euo pipefail
test -z "$(git status --porcelain)"
export CARGO_HOME="$PWD/.cargo-home"
export CARGO_TARGET_DIR="$PWD/target"
export MYR_BUILD_REVISION="$(git rev-parse HEAD)"
out="$(mktemp -d)"
rustc -vV > "$out/rustc-vV.txt"
target="$(sed -n 's/^host: //p' "$out/rustc-vV.txt")"
cargo fetch --locked --target "$target"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=/src/myr"$'\x1f'"--remap-path-prefix=$CARGO_HOME=/cargo"
cargo build --locked --offline --release -p myr-lsp -p myr-language --bins
python3 -I -B tools/distribute.py tools "$out/myr-tools" --archive \
  --server target/release/myr-lsp --config target/release/myr-config \
  --target "$target" --revision "$MYR_BUILD_REVISION"
python3 -I -B tools/distribute.py neovim "$out/myr.nvim" --archive \
  --revision "$MYR_BUILD_REVISION"
printf 'Review the exports in %s\n' "$out"
```

Compiler diagnostics can embed absolute source paths even in optimized
binaries. The build remaps both the source and the Cargo cache. Review paths
introduced by other tooling separately. The exporter rejects binaries that
still contain the checkout or Cargo home and refuses stale dependency inputs.

## Review the contents

Check the two `SOURCE.json` manifests against the source revision, the compiler
record and your independent build log. Review the [third-party notices](../THIRD_PARTY.md).
The tools exporter reads the locked, offline Cargo graph for the target. Its
`THIRD-PARTY/inventory.json` covers both tools' normal and build dependencies.
Workspace features can pull in extra sources. The list does not describe which
object code survived linking. Inspect the native library list separately.

Review the actual notices, their scope and any additional source obligations.
Stop on unknown terms or missing attribution. Repeat both exports from the same
binaries into a second empty directory using the same basenames. Compare the
archive bytes with `cmp`. A match verifies packaging determinism only.

## Test outside the build shell

Copy `tools/verify_distribution.py`, the two archives, their adjacent
`.sha256` files and the compiler record to a separate directory on a trusted
native test machine. Prepare `release.json` from the approved build record.
See `python3 -I -B verify_distribution.py --help` for the exact fields.
Supply the SHA-256 hashes of both reviewed archives and the dependency
inventory. A sidecar from the download alone cannot establish provenance.

Choose `relocatable` for a system-library-only archive. Choose `store` only
for a Nix-dependent installation with the required store closure available.
Use an absolute path to a trusted Neovim 0.11 or newer. Use only owner-reviewed
artifacts. This test executes the supplied programs and plugin.

```bash
python3 -I -B verify_distribution.py --trusted-owner-build \
  --tools myr-tools.tar.gz --neovim myr.nvim.tar.gz \
  --expect release.json --compiler-info rustc-vV.txt \
  --nvim "$(command -v nvim)" > verification.json
```

Keep the result with the build record. Check architecture, dynamic libraries,
permissions and each extracted file hash. The launch test creates a temporary
home and configuration, then exercises the CLI, server over stdio, diagnostics,
syntax, help and editor health. It makes no assertion about other hosts.
Run the [privacy checks](releases.md) on every extracted deliverable before
authorizing distribution.
