# Framework UI styling reference

This is the current visual contract for `myr` and its playground.
Consult it before changing a component's appearance. The framework README
documents interaction and configuration APIs.

## Terminal palette and surfaces

- Use the terminal's foreground/background and named ANSI colors through `Theme`.
  The approved focus highlight is the one RGB exception: muted lavender
  `#2b273f`, set centrally in `Theme::focus_highlight`. Pane backgrounds remain unchanged.
- Panes share the terminal background. Borders, titles and spacing distinguish
  them; panes do not get their own background fills.
- A floating view clears the area it covers so underlying content cannot bleed
  through. Clearing uses the terminal background, not a new surface color.
- “White” text here means the normal terminal foreground, which is white in the
  reference dark terminal theme. This is separate from the explicitly white
  background used only by the monochrome focus fallback.

## Semantic styles

Use `theme::Role`, `Theme::cursor` / `Theme::on_cursor` and `Theme::marked` rather
than assigning colors or modifiers in individual views.

| Role/state | Current rendering | Intended use |
| --- | --- | --- |
| `Text` | Terminal foreground | Main content, names, input text and descriptions |
| `Muted` | Dim terminal foreground | Supporting text, labels, metadata and rules |
| `Strong` | Bold foreground | Titles, important values and totals |
| `Keybind` | Bold foreground; explicitly clears inherited color and dimming | Displayed keys and exact-case mnemonic characters |
| `Accent` | ANSI magenta | Focused pane border/title, active screen label, input prompt marker and scroll thumb |
| `Positive` | ANSI green | Positive result/status when relevant |
| `Negative` | ANSI red | Negative result/error when relevant |
| `Warning` | ANSI yellow | A warning requiring attention |
| `Chart` | ANSI blue | Chart marks |
| `Busy` | ANSI blue | Animated compact loading spinner |
| `CodeKey` | ANSI cyan; bold foreground in monochrome | Quoted or unquoted object keys (optional `json5` feature) |
| `CodeString` | ANSI green; normal foreground in monochrome | String values, including their quotes |
| `CodeNumber` | ANSI yellow; normal foreground in monochrome | Numeric literals, including hex, Infinity and NaN |
| `CodeLiteral` | ANSI magenta; bold foreground in monochrome | Boolean and null literals |
| Focused row/button/select option | Muted lavender background, bold primary text, dim secondary text; semantic colors retained | One shared focus treatment across the framework |
| Row marker | Magenta `▐` in the left border cell; focus background fills the padding up to the row | Marker extends inward from the border, with no gap or reserved table column |
| Marked row | Magenta primary/name cell; bold foreground in monochrome | Persistent selection, including under the cursor |

`Keybind` is independent of `Strong` and `Accent` even though it currently shares
bold foreground with `Strong`. Future keybind styling changes belong in this one
role. Do not give shortcuts a different style based on where they appear.

## Keybind hints in every context

The playground exposes shortcuts through contextual help (`?`) and useful UI
labels such as pane titles, sort and filter state. Avoid standalone shortcut
reminders in footers, including the Help pane. Framework applications may still
compose arbitrary header/footer content.

| Location | Keybind styling | Surrounding styling |
| --- | --- | --- |
| Pane title | Exact bound character, e.g. the `w` in `Text preview` | Focused title magenta; unfocused title dim |
| Screen navigation | Available numeric/letter shortcut, e.g. `2` | Exact active screen label magenta; other labels dim, including ancestors of a nested screen |
| Pane or screen header | Key token, e.g. `/` and `s` | `Filter:` / `Sort:` labels dim; values use their content role |
| Pane or screen footer | Key token, e.g. `Enter`, `Esc`, `:w` | Action descriptions and separators dim |
| Contextual help | Keys in the key column | Scope headings bold, task groups dim, descriptions normal |
| Pending-prefix help | Keys/continuations | Action descriptions normal |
| Button | Exact bound character, e.g. `s` in `[ save ]` | Remaining label normal; focused button uses cursor styling |

- The framework preserves the host's pane title casing. `CommandDialog::with_title` and
  `FileBrowser::with_titles` customize titles of those compositions.
- Do not underline mnemonics or change their case. A bold `T` means uppercase `T`.
- A keybind hint is not an accent. In particular, `/` and `s` above a table are
  foreground hints, not magenta and not dim.
- The live `:` or `/` input prefix is an active prompt marker, not a hint about
  a key the user could press. It retains the accent role.
- Disabled screen navigation remains dim while typing or inside a floating task.
- Focused rows, select options and buttons all retain foreground keybind text
  and bold weight on lavender. In monochrome, keybinds become black on the white
  focus background. Marked names retain magenta when color is enabled.
- Use the active keymap as the source of available actions. Styling a hint does
  not create a binding, and disabled actions must not appear available.

For arbitrary composed content, use `theme.span(keys, Role::Keybind)` alongside
separate label/value spans. For a conventional shortcut row, use:

```rust
let hints = theme.hint_line(&[("s", "Save"), ("Esc", "Cancel")]);
let footer = Footer::new(hints);
```

`hint_line` returns a normal styled `Line`; it does not impose a location, layout,
or interaction. `Pane::controls`, `Footer`, picker hints and ordinary Ratatui
paragraphs can consume it. Keep keys separate from prose; do not infer keybinds by
parsing an arbitrary text string. Use `pane::shortcuts` for a compact row derived
from registered actions.

## Component appearance

| Element | Style and layout |
| --- | --- |
| Screen header | Bold breadcrumb/title and persistent screen navigation; framework hosts may supply arbitrary content |
| Screen footer | Playground shows mode; no permanent shortcut wall. `?` provides key discovery |
| Pane | Single-line border and inset title; one terminal column of horizontal inner padding; no extra form-specific margin |
| Pane loading status | Right-aligned title content: blue braille spinner, normal foreground Loading/Refreshing label, dim foreground elapsed seconds. Explicitly resets inherited title colour/dimming, including in a focused pane. Spinner disappears when no load is pending; failed reads show a static red `! Failed`, with no elapsed time |
| Pane focus | Magenta border/title, keeping mnemonic foreground. Unfocused border/title dim |
| Pane controls | One row below the title, above content; hints use `Keybind`, explanatory labels use `Muted` |
| Pane footer | `Footer` reserves space at the bottom of the pane's content area, independent of body length |
| Table/list | Dim column headings and horizontal rules; normal content unless a column has a semantic role; numeric columns right-aligned. With mouse navigation enabled, clicking an enterable body row immediately focuses it, then invokes Enter after a short pause (200 ms in the playground); chrome only focuses the pane |
| Table selection | Full-width lavender cursor row with bold primary text; magenta marked names remain visible when focused. Optional `▐` replaces the focused row’s border segment, with highlighted padding joining it to the row; text alignment stays intact |
| Table footer | Bottom-anchored totals with one dim rule above; `with_footer_rows` aligns multiple total rows to the body columns. Hosts choose meaningful totals and their semantic styles |
| JSON/JSON5 viewer | Optional `json5::highlight` supplies styled lines; comments and punctuation use `Muted`. Preserve source spelling, whitespace and line breaks. No pane background fill |
| Diagnostic viewer | Host source/context dim, timestamp and operation bold, errors red, trace/details normal. Filter control uses the standard keybind/label/value roles; active input uses the host input-area policy. Wrapped scrolling and the standard overflow marker; host supplies pane title, focus and placement |
| Text preview/viewer | Normal wrapped body, bold record title, dim metadata; scroll instead of clipping inaccessible content |
| Scroll marker | Right-side dim track and magenta thumb; reserve a gap before it; show only when content overflows |
| Text input/textarea | Same pane border/title rules as other content; normal text and terminal caret while editing. Labels name the field; current values belong inside it. Optional empty-value placeholders use `Muted` and never become input values |
| Select input | Normal options; current option uses shared cursor style; same scroll marker when options overflow |
| Button | Bracketed label with exact-case keybind mnemonic; focused button uses shared cursor style; no underline |
| Command completion | Headerless table with no footer: content-sized single-word/camelCase names, a two-space column gap, then dim descriptions using the remaining width. Current option uses table-row styling |
| Choice list | Headerless table with no footer; content-sized columns use the same two-space gap as tables. One focused pane with normal filtering/scrolling; sorting does not require a separate preview |
| Search composition | Optional prompt, results and preview panes; each follows ordinary pane styling, not an external fzf UI |
| History | Fixed or floating choice list in host-supplied order; screen titles normal and clipped to fit, route context and Current label dim. Omit empty context columns and hide context on narrow panes; shared filtering and scrolling, no separate preview or shortcut footer |
| Help | Focused floating pane; aligned group/key/description columns, with filtering and scrolling |
| Chart | ANSI blue marks, bold values, normal labels; can be a focusable pane without record actions |

`Pane::title_right` accepts arbitrary styled content and clips it with room for
the left title. `LoadingIndicator` supplies the compact spinner at a 110 ms cadence
with optional elapsed seconds; it does not own a timer or change pane focus.
Its normal foreground label remains normal when the pane is focused or unfocused.
`LoadStatus` composes that indicator with a static `! Failed` title when a read
fails. Both the exclamation mark and label use `Negative`, independently of pane
focus. Show the error in red in the body, without an empty-state placeholder;
keep any previous data visible when a refresh fails. Retry replaces the failure
status with activity. Idle, cancelled and successful reads have no title status.
No Loaded badge is added on completion. Any persistent loaded status or last-load
time belongs in host-chosen controls/footer content. In monochrome, the spinner
uses normal foreground and elapsed time stays dim.

Input placement is configurable at app, screen and pane levels. Reserved rows
remain empty when inactive. Bottom-border inputs cover only prefix + current
query + caret/padding, preserving the rest of the border. Overlays clear only
their own surface and restore underlying content when closed. Pass the whole pane
rectangle to `InputLine::render_on_border`; it excludes both corner cells even for
long input. `InputLine::render` accepts precomputed input-safe bounds from
`InputRegions`, not the outer pane rectangle. These are layout
policies, not different palettes.

`Table::render` returns the visible cursor row bounds, or `None` when no cursor
is drawn. A bordered host can pass these to `pane::row_marker` alongside its pane
rectangle. This leaves table widths and text alignment intact; borderless tables
can omit the decoration. The right-half block `▐` occupies the border cell;
its outward half retains the terminal background. Fill the existing left padding
with the focus background so the row meets the marker without a gap. Redraw the
pane each frame to restore its border and padding on movement or loss of focus. `Theme::focus_highlight` controls the
shared background for rows, buttons and select options, independently of pane surfaces.

Components remain composable. A picker is one useful composition, not the
required layout for every list. Forms, editors, help and previews can be placed
in screen panes or floating layouts using the same styling primitives.

## Monochrome and review

With color disabled, preserve hierarchy through dim/bold text. Keybinds remain
bold and undimmed. Marked names become bold; row focus falls back to the existing
white background with black/dark-gray text. Border markers use normal foreground.
Monochrome does not mean unstyled output.

Before accepting a styling change:

1. Check normal, focused, marked, and focused-plus-marked states where relevant.
2. Check hints in titles, controls, footers and help. A dim or magenta parent must
   not override `Keybind`; focused controls must keep readable hint text in color and monochrome.
3. Preserve padding, bottom-anchored footers and space for scroll markers.
4. Inspect the synthetic playground at 80 and 120 columns, plus monochrome.
   A passing text assertion alone does not verify appearance.
5. Run the focused framework checks.
   Update this reference when the agreed style changes.

Implementation entry points: `src/theme.rs`, `src/pane.rs`, `src/table.rs`,
`src/button.rs`, `src/screen_navigation.rs`, `src/help.rs`, `src/scroll.rs`,
`src/input_area.rs`, `src/picker_view.rs`, `src/loading.rs` and `src/form.rs`.

Sortable table columns declare their styled display and raw sort value together
with `sort_by`; use `unsortable` for actions and mixed values without a
meaningful common order. Every sortable table declares one default column and
direction; its sort control shows that default immediately (never a dash), then
the user's selected override. Apply the same order before the first render and
when rebuilding visible rows. Render a sort control only when the table exposes sort
choices. Choice, command and navigation lists keep their host-defined order.

The optional period picker uses an expression field and the shared preset select
in a compact form. Open select options support j/k and mouse selection; choosing
an option previews the range, while Apply confirms it. There are no separate
start/end inputs. The bottom-anchored preview uses Strong for resolved bounds and
Negative for errors; reference date/year use Muted. Hosts choose placement.

A host can place the period in a report pane's right title. Its label and dropdown
indicator use Muted, the range uses Text. `Pane::title_right_area` provides the
same clipped region used by rendering so hosts can make that title clickable.


Form command input uses the same focused command-pane appearance and headerless
name/description columns as other command lists. `FormSession` provides a compact
local composition by default; hosts can supply their own command presentation.
The period preset field shows a matching preset name when opened, reserving the
dim Custom range placeholder for a range without a matching preset.

Configured pane titles may use `Pane::with_title` after `Pane::from_definition`.
It keeps the declared shortcut's exact character, recomputing its byte position in
the new title. Hosts that require a mnemonic must reject titles lacking that
character; the primitive otherwise renders the title without an inert hint.
