# Review a Myr API change

Compare the proposed source revision with the last compatible revision.
For a first release, record the exact development baseline you used. A
successful workspace build can miss a break in another crate's trait
implementation, feature selection or exhaustive match.

## Compare the public surface

1. Use the same pinned compiler for both revisions. Generate Rust documentation
   separately for `myr` with no optional features, with each changed feature
   combination and with all features. For example, run
   `cargo doc --locked -p myr --no-default-features --no-deps`. Retain each
   result before changing builds. Include any affected companion crates.
2. Compare the exported paths and signatures, including re-exports and
   generated code. Review source and tests for behavior changes
   behind unchanged signatures. Use the
   [public contracts](../crates/myr/docs/reference/public-api.md#compatibility)
   to classify each difference.
3. Record the old and new usage, affected callers and features, required
   migration and test result for each incompatibility. Check the release
   level against the [release policy](releases.md). Compare
   [documentation warnings](../tools/missing_docs.py) separately. The
   [Rust checks](ci.md#choose-a-suite) require documented public items and
   valid Rustdoc links in both the full workspace and minimal Myr builds.
   Compare the item lists too. A removed method can leave both documentation builds green.

| Change | Try this as a caller |
| --- | --- |
| Trait, enum or struct | Implement the old trait, match every variant and construct the old literal. Look for tighter bounds and new required fields. |
| Cargo feature or derive | Compile with default features disabled. Rename the dependency and check `#[widget(crate = ::ui)]`. |
| Terminal dependencies | Pass `myr::render::Frame` and `myr::crossterm` events through existing host signatures. Check the [direct widget example](../crates/myr/docs/ui-styling.md#use-a-ratatui-widget-directly). |
| Input or settings | Exercise old command names, aliases, `Action::Custom` tokens, defaults and errors. Check the resulting state. |

## Check independent callers

From the [development shell](contributing.md), with locked dependencies
already cached, run the relevant checks serially.

```sh
python3 -B tools/check_features.py consumer
python3 -B tools/check_features.py macro-consumer
python3 -B tools/check_quickstart.py --terminal
```

The first renders a pane without optional features. The second exercises
a renamed derive dependency. The last builds the starter and both guides
with `layout-config` and checks editing, saving and quitting with two themes.
These separate projects use local sources and seed their locks from the
workspace. Also test a fresh minimal host and a configured host against
the exact Git revision before claiming a clean install.

## Trace one key

Focus the first row of a two-row table in Normal mode. Press `j` once. Follow
[dispatch to the widget](../crates/myr/docs/reference/public-api.md#input-ownership).
The dispatcher resolves `j` to `Action::Down`. The table should move to
row two and return `Outcome::Handled`. Check that the host stops there.
Repeat in a filter where `j` should edit the query. Record the input owner
in each mode.
