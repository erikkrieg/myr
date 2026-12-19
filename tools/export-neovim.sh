#!/usr/bin/env bash
set -euo pipefail
if [[ $# -lt 1 || $# -gt 2 || -z $1 ]]; then
  echo "Usage: bash tools/export-neovim.sh DESTINATION [REVISION]" >&2
  exit 2
fi
export GIT_ALLOW_PROTOCOL='' GIT_NO_LAZY_FETCH=1 GIT_NO_REPLACE_OBJECTS=1
commit=$(git rev-parse --verify --end-of-options "${2:-HEAD}^{commit}")
dest=$1
if [[ -e $dest || -L $dest ]]; then
  echo "Choose a new destination." >&2
  exit 1
fi

files=(
  LICENSE-MIT LICENSE-APACHE README.md ftdetect/myr.vim syntax/myr.vim
  lua/myr/init.lua lua/myr/health.lua lsp/myr.lua doc/myr.txt ftplugin/myr.lua
)
if command -v sha256sum >/dev/null; then
  digest=(sha256sum)
else
  digest=(shasum -a 256)
fi

manifest=$(git cat-file blob "$commit:Cargo.toml")
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' <<< "$manifest")
minimum=$(sed -n 's/^rust-version = "\([^"]*\)"$/\1/p' <<< "$manifest")
catalog=$(git cat-file blob "$commit:crates/myr-language/src/catalog.rs" |
  sed -n 's/^pub const VERSION: u32 = \([0-9][0-9]*\);$/\1/p')
[[ -n $minimum && -n $version && $catalog =~ ^[0-9]+$ ]] || {
  echo "Could not read source versions." >&2
  exit 1
}

mkdir -p -- "$(dirname -- "$dest")"
mkdir -- "$dest"
for file in "${files[@]}"; do
  case "$file" in
    LICENSE-*) source=$file ;;
    *) source=editors/neovim/$file ;;
  esac
  [[ $(git ls-tree "$commit" -- "$source") == '100644 blob '* ]] || {
    echo "Expected a regular file in the selected revision: $source" >&2
    exit 1
  }
  mkdir -p -- "$dest/$(dirname "$file")"
  git cat-file blob "$commit:$source" > "$dest/$file"
done

# Write the manifest last so an interrupted export cannot pass verification.
metadata=$(for file in "${files[@]}"; do
  sum=$("${digest[@]}" < "$dest/$file")
  printf '%s\t%s\n' "$file" "${sum%% *}"
done | jq -Rne --arg revision "$commit" --arg version "$version" --arg rust "$minimum" \
  --argjson catalog "$catalog" '{
    repository: "https://github.com/erikkrieg/myr", revision: $revision,
    version: $version, catalogVersion: $catalog, neovimMinimum: "0.11", rustMinimum: $rust,
    sha256: (reduce inputs as $line ({}; ($line | split("\t")) as $pair | .[$pair[0]] = $pair[1]))
  } | select(.sha256 | length == 10)')
printf '%s\n' "$metadata" > "$dest/SOURCE.json"
