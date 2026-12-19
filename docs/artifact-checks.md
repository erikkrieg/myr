# Verify Myr source and the Neovim runtime

[Contributing](contributing.md) / [Distribution maintenance](distributions.md)

Use a clean checkout of the exact revision in the pinned development shell.
Record the revision, platform and checks privately. Follow the
[release policy](releases.md) before publishing any source.

## Check the local packages

```sh
test -z "$(git status --porcelain)" &&
  git rev-parse HEAD &&
  bash tools/ci.sh packages
```

The package check builds from the locked sources. It checks the CLI and
server executables, all five demos, bundled licenses, palette notices and
the standalone Neovim files. It then launches each installed demo in a
temporary terminal and verifies a user action.

For release review, compare the revision reported by each locally built
tool with the full reviewed Git commit. Treat a development stamp or a
dirty build as incomplete.

```sh
config=$(nix build --no-link --print-out-paths .#myr-config) &&
  "$config/bin/myr-config" --version
server=$(nix build --no-link --print-out-paths .#myr-lsp) &&
  "$server/bin/myr-lsp" --version
```

## Verify an exported runtime

Use Bash, Git, `jq` and `sha256sum` from the pinned shell. The following
commands export the reviewed revision and compare every file with Git.
The manifest alone cannot establish that its contents came from a trusted
revision.

```bash
set -euo pipefail
revision=$(git rev-parse HEAD)
out=$(mktemp -d)
just dist-neovim "$out/myr.nvim" "$revision"
manifest="$out/myr.nvim/SOURCE.json"
jq -e --arg rev "$revision" '.revision == $rev and (.sha256 | length == 10)' "$manifest"
for file in LICENSE-MIT LICENSE-APACHE README.md ftdetect/myr.vim syntax/myr.vim \
            lua/myr/{init,health}.lua lsp/myr.lua doc/myr.txt ftplugin/myr.lua; do
  case "$file" in
    LICENSE-*) source=$file ;;
    *) source=editors/neovim/$file ;;
  esac
  git cat-file blob "$revision:$source" | cmp - "$out/myr.nvim/$file"
  digest=$(sha256sum < "$out/myr.nvim/$file")
  test "${digest%% *}" = "$(jq -r --arg name "$file" '.sha256[$name]' "$manifest")"
done
test "$(find "$out/myr.nvim" -type f | wc -l)" -eq 11
test -z "$(find "$out/myr.nvim" ! -type d ! -type f -print)"
MYR_NVIM_RUNTIME="$out/myr.nvim" just test-ui neovim
```

Include the export in the [private candidate review](ci.md#review-an-exact-candidate-privately).
Do not publish built executables, generated logs or the review directory.
