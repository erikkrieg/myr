# Dependency checks

In the [pinned shell](contributing.md), check the exception deadline and
the locked workspace against RustSec.

```sh
bash tools/ci.sh advisories
```

Check `cargo tree --workspace --locked --all-features -i serde_json -e features`
after an update. A dependency floor also protects new consumers resolving without
this workspace's lockfile. Keep direct JSON requirements at 1.0.157 or newer.

## Inputs

The shared parser caps a document at 1 MiB. Catalog files have a 4 MiB limit.
The language server also decodes protocol messages into JSON values through
`lsp-server`. The document limit applies after transport decoding. A local
editor should launch it over stdio. Do not expose it as a network service.
Both typed decoding and dynamic values need the patched parser. Keep parser,
catalog, wire protocol and compatibility cases in the test run.

## Calendar compatibility window

The framework maintainers own a single advisory exception for
[chrono](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) through
2027-01-31 UTC. This covers maintenance status alone. Check new advisories
independently. Starting 2027-02-01 UTC, the local check and `just check` fail
while `deny.toml` still ignores this advisory. The [deadline check](../tools/check-dependencies.nix)
also tests the boundary using fixed dates.

The public date and weekday types in `myr-period` are aliases. Replacing them
changes callers' types. Applications can leave `period-picker` disabled. Check
that neither `myr-period` nor `chrono` appears in the minimal runtime tree.
The calendar tests cover inclusive bounds, leap years, week starts and
round trips through expressions and report dates.

```sh
tree=$(cargo tree --locked -p myr --no-default-features \
  -e normal --prefix none --color never) || exit 1
if printf '%s\n' "$tree" | grep -E '^(myr-period|chrono) '; then exit 1; fi
cargo test --locked -p myr-period
```

Before February 2027, compare a maintained civil-date implementation against
the pinned Rust compiler on each supported target. Include an external
consumer test, the years 0001 through 9999, leap days, week-start policy,
inclusive ranges and report/configuration round trips. Document the type
migration, require review of any breaking change and remove the exception.
Stop the release if the date passes without that decision.
