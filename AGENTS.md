# Working on Myr

- Keep the framework independent of applications. Widgets own presentation and input;
  panes own placement and focus; hosts own domain models and background work.
- Shared queries and writes outlive individual consumers. Apply write results to
  app-owned data before routing optional feedback to the originating view.
- Read `crates/myr/docs/architecture.md` before changing these boundaries.
- Follow `docs/architecture.md` for the layout/language/runtime boundaries.
- Layout geometry is flat equal cells and rectangular spans. Use terminal-size
  conditions for alternative layouts; do not add tracks, configurable gaps, or nested groups.
- Use the shared parser for `.myr` tooling. JSON5 widget settings are application-defined;
  do not reject or invent settings without the application's schema.
- Follow `docs/development-loop.md`: one pinned Nix shell, serial Cargo commands,
  bounded jobs, and focused validation. Never copy Cargo targets between checkouts.
- Use synthetic data only. Never commit application state, personal configuration,
  editor caches, generated traces, or credentials.
- Review and commit completed changes. Preserve unrelated edits and stop only
  processes started for the task.
- Keep comments concise and explain non-obvious constraints rather than code behavior.

## Documentation

- Keep private issue tracker URLs and identifiers out of committed Markdown.
  Describe the behavior directly and link to repository documentation for context.

- Follow `docs/documentation-style.md`; use `$readme-skills` for README work and
  `$diataxis-documentation` for guides, reference, and explanations when available.

- Framework-user docs teach building a TUI in the reader's own Rust app. Quickstarts
  must show dependency setup, complete minimal code/configuration, running it, and
  expected output without requiring a Myr checkout or workspace `just` commands.
- Keep local checkout, development-shell, `just`, test, and maintenance workflows in
  contributor docs. Myr is Nix-first: offer optional demos through verified flake-based
  `nix run` commands without a manual checkout; demos are separate from getting started.
- Keep editor tooling brief in the README's `.myr` language section and link to
  dedicated syntax-highlighting and LSP setup pages for framework users.
- Use diagrams, real TUI captures, small comparison tables, and GitHub callouts
  where they explain more clearly than prose. Color must also have a text label.
- Generate screenshots from runnable synthetic examples with the PTY capture tool;
  label explanatory illustrations separately. See `docs/assets/README.md`.
- Keep overview pages short and link to focused concepts, recipes, and reference.
  Add behavior to its topic rather than appending paragraphs to architecture.
- Add a collapsible table of contents near the top of the README and longer guides;
  keep its links aligned with the page headings.
- Keep the README opening ordered as contents, hero capture, centered project links,
  introduction, and Quickstart. Capture provenance belongs in contributor docs.
- Preserve ownership/lifecycle guarantees and verify links and examples when moving docs.
