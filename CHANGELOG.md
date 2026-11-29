# Changelog

## Unreleased — 0.1.0 development

- Flat equal-cell grids with rectangular pane spans and terminal-size variants.
  Grid settings and nested groups have been removed. Re-export catalogs with
  format 6; see [migration notes](docs/releases.md).

- Separate shared layout model, language tools, terminal framework and Neovim runtime.
- Small public-API starter and focused learning guide.
- Neovim native help, health checks and defaults that preserve user settings.
- Optional application catalogs for declared-setting validation, completion and provenance.
- Recovering editor parsing; strict runtime validation remains unchanged.
- Comment-preserving settings/grid formatting through CLI and LSP.
- Opt-in durable scoped drafts with restart recovery and destination conflict checks.
- Tool source identity and reproducible distribution archives with manifests.

See `docs/releases.md` for compatibility, qualification and manual release steps.
