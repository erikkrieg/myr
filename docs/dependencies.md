# Dependency checks

Run `cargo deny --locked --all-features check advisories` on a complete checkout.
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
2027-01-31. This covers maintenance status alone. Check new advisories
independently. The public date and weekday types in `myr-period` are aliases.
Replacing them changes callers' types. Until the migration, applications that
do not need a date picker can leave `period-picker` disabled. Verify with
`cargo tree -p myr --no-default-features -e normal`.

Before February 2027, compare a maintained civil-date implementation against
the pinned Rust compiler on each supported target. Include an external
consumer test, the years 0001 through 9999, leap days, week-start policy,
inclusive ranges and report/configuration round trips. Document the type
migration, require review of any breaking change and remove the exception.
Stop the release if the date passes without that decision.
