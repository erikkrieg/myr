# Documentation style

Write primarily for a Rust developer building a TUI in their own application.
Help them add Myr as a dependency, run their first app, and understand widgets,
panes, screens, and configuration through concrete examples.

## Users and contributors

Keep two distinct paths:

- **Framework users:** build their own Rust application, configure its UI, and set
  up editor support. Do not assume a Myr source checkout or workspace tooling.
- **Framework contributors:** clone Myr, enter its development shell, use `just`,
  develop examples, run tests, and maintain the framework. Put these workflows in
  clearly identified contributor documentation and link to them when relevant.

The README quickstart and starter guide must show adding the supported dependency,
a complete minimal Rust application, any required `.myr` file, the run command,
and the expected result. Editing strings in Myr's bundled examples is not a
substitute for teaching library adoption. The small app should demonstrate
Myr's modal interaction and `.myr` configuration, with a short keyboard exercise
and an observable configuration change. Use shared components, not a hand-built
interaction that hides what the framework provides.

Myr is Nix-first. Offer optional demos through verified flake-based `nix run`
commands that do not require a manual checkout. Check actual flake exports and
private-repository access requirements before documenting commands. Keep demo
exploration separate from the main build-your-own-app learning path. Nix-based
user setup must not depend on Myr's contributor workspace.

Audit commands by audience: `just` and commands depending on Myr's repository
layout belong in contributor docs. Preserve useful instructions by moving them,
not by deleting contributor guidance.

Keep the README's editor-tooling coverage brief, under the `.myr` configuration
language section. Link to dedicated syntax-highlighting and LSP setup pages that
serve framework users without assuming they are developing Myr itself.

## Authoring skills

- Use `$readme-skills` for the repository README and its presentation.
- Use `$diataxis-documentation` for tutorials, how-to guides, reference, and
  conceptual explanations. Choose the skill appropriate to the page; do not run
  both workflows over every file.
- These skills are installed locally in `~/.codex/skills/`. They are authoring
  aids, not project dependencies. This brief and the user's requests take
  precedence over their generic templates.

## README presentation

Lead with modal interaction and high configurability as defining features of Myr.
User-facing Cargo dependencies and Nix setup/demo commands should follow `main`,
without hardcoded commit hashes. Release provenance belongs in contributor docs.

Use the [Ratatui README](https://github.com/ratatui/ratatui) as the visual
reference. Study the rendered page, including its hierarchy, spacing, color,
media, and navigation; matching its section names alone is insufficient.

Keep the opening ordered as:

1. Collapsible table of contents.
2. A sharp, representative capture of Myr showing a useful variety of panes.
3. Compact, centered project links and genuinely useful, verified badges.
4. A short introduction explaining who Myr serves and what it enables.
5. A runnable quickstart that builds the reader's own Rust app with Myr.

Use screenshots captured from real TUI output with synthetic data. Follow
[the capture instructions](assets/README.md). Check legibility at the displayed
README width, not only by zooming into the source image. Choose an example that
shows meaningful variety without crowding the page.

Keep capture provenance, validation notes, and authoring process explanations
in contributor documentation or the handoff, not in reader-facing captions.

## Guides and explanations

- Start with the reader's task or question, then a concrete example.
- Use short sections with descriptive headings and paragraphs that develop one idea.
- Choose tables for comparisons, numbered steps for procedures, and diagrams for
  relationships. Use emphasis and callouts selectively to establish hierarchy.
- Show small code or configuration examples near the concepts they explain.
- Introduce unfamiliar terms before depending on them. Link to deeper reference
  instead of interrupting a first-use guide with exhaustive detail.
- Preserve technical guarantees and describe only behavior supported by the code.
- Omit filler, promotional claims, repetitive summaries, and process commentary.

## Review before handoff

First ask: can a Rust developer build their own application using this page?
Validate the consumer setup outside Myr's workspace so inherited dependencies,
features, and local paths cannot hide missing instructions. Working demo commands
and attractive formatting do not establish a successful library quickstart.

Inspect the rendered README and materially changed guides at normal reading size.
Compare the opening against the visual reference. Check that navigation is clear,
images and code are readable, and the page can be scanned without reading every
paragraph. Passing Markdown or link checks does not establish visual quality.

Use focused checks for changed links and examples. Documentation-only changes do
not require unrelated Rust builds or full test suites. Report what was inspected
and any remaining uncertainty in the handoff rather than adding it to the docs.
