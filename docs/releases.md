# Myr releases and compatibility

Myr is in pre-1.0 development. The manifest version `0.1.0` identifies a
development line. Use the **full source revision** to identify a build.
The initial release scope is source, with separate checks for any standalone
tools or Neovim runtime. This scope excludes registry packages and demo
binary archives.

<details>
<summary>Table of contents</summary>

- [Choose a revision](#choose-a-revision)
- [Compatibility](#compatibility)
- [Test an upgrade and rollback](#test-an-upgrade-and-rollback)
- [Upgrading this development line](#upgrading-this-development-line)
- [Check a release candidate](#check-a-release-candidate)
- [Release decisions](#release-decisions)

</details>

## Choose a revision

| Goal | What to use |
| --- | --- |
| Follow development | The guides track `main`. A new resolution can pick up breaking changes. Existing Cargo locks retain their resolved commit. |
| Reproduce a build | Use the full commit in Cargo's `rev` **instead of** `branch`, commit the consumer's `Cargo.lock` and build with `--locked`. For Nix, retain `flake.lock` with the same revision and source hash. |
| Evaluate a release | If a signed tag is available, verify its target and use the recorded commit, matching documentation and checked artifacts. |

Fixes target the current development line. Do not assume older pins receive
backports. If a historical pin is unavailable, keep its lockfile intact and
choose a retrievable revision explicitly. Avoid global Git URL rewrites.

## Compatibility

- **Platform and tools.** Initial testing covers Apple silicon macOS only
  (`aarch64-darwin` in Nix, `aarch64-apple-darwin` in Rust). Other flake
  outputs do not establish support. Rust 1.90 is the minimum. Neovim 0.11
  or newer is needed for the LSP setup and health checks.
- **Rust and `.myr`.** Patch releases preserve public behavior and accepted
  configuration. Breaking changes require migration notes and a minor
  version bump before the next tagged release. Review changes to defaults,
  command aliases and feature combinations as well as signatures.
- **Tools.** Match `myr-config`, `myr-lsp` and the Neovim runtime to the
  framework revision. The plugin contains no server. Re-export the app's
  [catalog](catalogs.md#catalog-compatibility) after changing defaults or
  declared settings. Readers expect **format 6**. Without a catalog, syntax checks
  cannot validate the app's settings.
- **Drafts.** Optional configuration recovery uses **version 2** metadata.
  Preserve version 1, unknown or mismatched state for
  [manual rescue](config-recovery.md#rescue-a-draft-without-trusted-metadata).

## Test an upgrade and rollback

1. Close the app and external editors. Retain the working commit, locks,
   tool versions, configuration and complete recovery directory privately.
2. In a separate environment, apply the [migration notes](../CHANGELOG.md)
   to a copy. Rebuild the host, refresh its catalog and check startup, an edit,
   reload and navigation with the selected profile.
3. If the upgrade fails, preserve any new edits separately. Restore the
   previous commit, locks, tools and matching files together. Reopen the
   same scope and verify the old behavior. Never replace an entire user
   configuration with a scoped draft.

## Upgrading this development line

See the [changelog](../CHANGELOG.md#interaction-changes) for navigation,
aliases, table selection and Flow. For Rust callers and existing layouts,
check these changes as well.

### General-purpose theme accents

Use `palette.accent2`, `Role::Accent2` and the custom color key `accent2` in
place of `palette.chart`, `Role::Chart` and `chart`. There is no `chart`
alias. Supply all four accents in direct `Palette` literals. Inheriting a
built-in palette fills omitted configuration values. Low RGB contrast
produces an advisory warning and still allows saving. See the
[palette reference](../crates/myr/docs/reference/palettes.md#four-accents).

### Restore flat responsive grids

`GridSpec` contains only `cells`. Replace `Track`, `GridSizing`,
`GroupSpec`, sizing builders and nested groups with `GridSpec::rows`.
Repeat pane names for rectangular spans. Choose alternative grids with
`LayoutSpec::variants` and `.myr` terminal-size conditions.

`ArrangeError` now has only `Pane(TooSmall)`. Use `Layout::availability`,
`pane_chooser` and `PaneHost::open`. Membership no longer needs a content
rectangle.

### Application settings

- Create `ApplicationDefinition` with `new(panes, screens)` or supply
  `settings` in struct literals.
- In `Overrides` literals, add `app: None` or use `..Default::default()`.
- For typed settings, use `SettingsContract` (alias `WidgetSettings`)
  and `ResolvedSettings` (alias `ResolvedWidgetSettings`).
- In scoped editors, handle `EditScope::Application` and `editAppConfig`.
- In `.myr` files, rename panes or screens called `app` in any letter case.

Use `with_app_settings` to register defaults and a decoder. Embedded values
override contract defaults. User values override both. Myr validates
`startScreen` separately. Apply it at startup and preserve the current
route and history on reload.

### Screen floating panes

Supply `floating` in `ScreenPatch` literals or use `..Default::default()`.
`ScreenSpec::with_floating(&["notes"])` declares optional panes outside
the grid. `Layout::panes()` includes them. Use `PaneHost::arrange` for
visible fixed targets. Screens without `floating` inherit an empty list
unless the app supplies one. Re-export catalogs to include floating panes
and application defaults.

### Advisory name diagnostics

`myr_language::diagnostics::warnings(document, catalog)` combines parser
warnings with case-mismatch analysis. `Document::warnings` remains the
parser-only list. Supply `related: Vec<Source>` when constructing a
`Warning`. Layout identity remains case-sensitive.

## Check a release candidate

- Review the [changelog](../CHANGELOG.md) against the public API diff.
  Record the commit, platform and [API comparison](api-review.md). Run the
  [relevant checks](testing.md), review [CI results](ci.md) and repeat
  the upgrade and rollback with synthetic files. Try a stale catalog and
  verify the re-export diagnostic. With unsupported recovery metadata,
  check that reopening and discarding both leave the draft intact.
- Before claiming anonymous access, verify HTTPS retrieval without existing
  Git configuration, credentials, an SSH agent, cached dependencies or
  preloaded flake inputs. Exercise both consumer profiles, all
  [five demos](contributing.md#maintain-distributions), CLI, server and
  plugin from clean directories.
- Check `myr-config --version` and `myr-lsp --version` against the commit.
  A `development` stamp cannot identify a release. Test the standalone
  runtime in Neovim without the checkout on its runtime path.
- Inspect the source and any [extracted tools and runtime](artifact-checks.md)
  for unintended files, local paths, secrets and missing notices. Record
  target, hashes and results. Before changing visibility, review
  hosted content, access, required checks and app permissions. Verify the
  [private reporting path](../SECURITY.md) as an outside contributor.

## Release decisions

Only the repository owner can authorize a release. Review and testing
alone grant no permission to share it. Obtain separate owner approval for
each tag, upload, external communication, repository setting or visibility
change. Record the exact revision, files and destination for each decision.

Follow the [signed tag and independent verification rules](commits.md#release-tags).
Hold the release if the signer, commit or digests cannot be verified. Never move a published tag.
