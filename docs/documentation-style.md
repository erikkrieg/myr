# Documentation style

Write for a developer who understands what Myr is for but has never used it.
Help them recognize what they can build, run a first example, and understand
widgets, panes, screens, and configuration through concrete examples.

## Authoring skills

- Use `$readme-skills` for the repository README and its presentation.
- Use `$diataxis-documentation` for tutorials, how-to guides, reference, and
  conceptual explanations. Choose the skill appropriate to the page; do not run
  both workflows over every file.
- These skills are installed locally in `~/.codex/skills/`. They are authoring
  aids, not project dependencies. This brief and the user's requests take
  precedence over their generic templates.

## README presentation

Use the [Ratatui README](https://github.com/ratatui/ratatui) as the visual
reference. Study the rendered page, including its hierarchy, spacing, color,
media, and navigation; matching its section names alone is insufficient.

Keep the opening ordered as:

1. Collapsible table of contents.
2. A sharp, representative capture of Myr showing a useful variety of panes.
3. Compact, centered project links and genuinely useful, verified badges.
4. A short introduction explaining who Myr serves and what it enables.
5. A runnable quickstart with an observable result.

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

Inspect the rendered README and materially changed guides at normal reading size.
Compare the opening against the visual reference. Check that navigation is clear,
images and code are readable, and the page can be scanned without reading every
paragraph. Passing Markdown or link checks does not establish visual quality.

Use focused checks for changed links and examples. Documentation-only changes do
not require unrelated Rust builds or full test suites. Report what was inspected
and any remaining uncertainty in the handoff rather than adding it to the docs.
