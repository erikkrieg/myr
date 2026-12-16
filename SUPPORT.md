# Get help with Myr

**Building a terminal app?** Start with [Your first Myr app](crates/myr/docs/getting-started.md).
For unexpected behavior, narrow it down to one interaction.

| What went wrong? | Start here |
| --- | --- |
| A key moves the wrong pane or changes the wrong row | [Input routing](crates/myr/docs/recipes/input-routing.md) and [navigation profiles](crates/myr/docs/reference/interaction.md#choose-navigation-keys) |
| An override has no effect | [Explain a setting](docs/catalogs.md#explain-an-override) |
| A draft will not reopen | [Rescue the draft](docs/config-recovery.md#rescue-a-draft-without-trusted-metadata) before trying another version |
| Highlighting, diagnostics or completion are missing | [Neovim](docs/neovim.md) and [language server](docs/lsp.md) |
| An upgrade changed behavior | [Changelog](CHANGELOG.md) and [compatibility](docs/releases.md) |

## Where to ask

Use this repository for the framework, bundled examples, `.myr` language,
CLI, server and Neovim runtime. Start in [myr-apps](https://github.com/erikkrieg/myr-apps)
for a problem specific to one of the six sample apps. If unsure, start where
you can reproduce it. One report is enough.

If Issues is available, search for the symptom first. For a non-sensitive
question or bug, include a tiny fictional example, the resolved Myr revision,
enabled features, terminal size, mode and keys. For example, say whether
Enter should enter the pane or activate a row. Use the
[bug template](.github/ISSUE_TEMPLATE/bug.md)
for a reproduction or the [proposal template](.github/ISSUE_TEMPLATE/proposal.md)
for a new behavior.

For suspected vulnerabilities, use [private reporting](SECURITY.md).
For conduct concerns, see the [code of conduct](CODE_OF_CONDUCT.md).
