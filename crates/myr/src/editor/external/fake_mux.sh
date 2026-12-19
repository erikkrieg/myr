set -eu
root=${0%/*}
printf '%s\0' "$@" | MYR_MUX_TEST="$root" "${test_binary:?missing test binary}" --ignored --exact editor::external::fake_mux::dispatch --nocapture >/dev/null
IFS= read -r response < "$root/reply"
printf '%s\n' "$response"
