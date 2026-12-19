# Contributing to Myr

Start with a small example of what a developer or terminal user should be
able to do. For questions, see [Support](SUPPORT.md). Follow the
[code of conduct](CODE_OF_CONDUCT.md) and keep
[security reports private](SECURITY.md).

## Choose the right repository

- **Myr** owns reusable widgets, input, pane layouts, the `.myr` language,
  `myr-config`, `myr-lsp`, the Neovim runtime and bundled framework examples.
- **[myr-apps](https://github.com/erikkrieg/myr-apps)** owns the six independent
  apps, their data, commands, files and product choices. A table can report
  which rows are marked. The app decides which rows a save may change.

Use [Myr’s drawing API](crates/myr/docs/ui-styling.md#draw-in-terminal-cells)
in bundled examples, including their previews and tests. Keep direct
backend usage in the [interoperability example](crates/myr/docs/ui-styling.md#use-a-ratatui-widget-directly).

When a sample exposes a shared problem, reduce it to a framework example.
Review the reusable behavior here first. Keep the app change separate and
test the proposed pair before landing both app locks together.
Link the two changes only where both are public.

## Prepare a change

1. Read the [workspace map](docs/architecture.md) and
   [development guide](docs/contributing.md). For new API, describe the
   caller, expected behavior and alternatives before widening the interface.
2. Reproduce the problem with fictional data. Add the smallest
   [check](docs/testing.md) that would catch it. For a UI change, inspect
   the affected state in a terminal. Keep raw recordings and personal
   configuration out of the change.
3. Update the relevant guide and [changelog](CHANGELOG.md). For changes
   visible to Rust callers or tools, follow the [API review](docs/api-review.md).
   Check [CI coverage](docs/ci.md).
4. Use a [squash title](docs/commits.md) such as
   `fix(table): preserve marks after filtering`. Describe user impact, checks
   and gaps, compatibility, migration and rollback. Put links to relevant
   public issues in the body. Omit private identifiers throughout.

## Review and handoff

The repository owner decides what belongs in Myr, resolves disagreements
about shared behavior and owns [release decisions](docs/releases.md).
If you step away, leave a short note on the change with the last working
step, checks and open questions. The owner can invite a successor or close
inactive work. A successor should credit prior contributions and rerun the
relevant checks. Silence does not transfer ownership or grant approval.

## Contributions and licensing

By submitting a contribution for inclusion, you offer it under both the
[MIT License](LICENSE-MIT) and [Apache License 2.0](LICENSE-APACHE),
so recipients can choose either. You keep your copyright. Submit only material
you have the right to share. Identify any third-party material, its source
and its license in your pull request and keep its attribution intact.
See [third-party notices](THIRD_PARTY.md).
