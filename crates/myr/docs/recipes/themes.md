# Choose or create a theme

[Documentation](../guide.md) / How-to / Themes

Set `theme` in your application's embedded `.myr` configuration or its user override:

```text
app { theme: 'lavender' }
```

Myr supplies four palettes. They cover panes, focus, tables, forms, logs, charts,
loading indicators, and JSON5 highlighting through shared semantic colors.

| Theme | Appearance |
| --- | --- |
| `terminal` | Your terminal's foreground, background, and ANSI colors; Myr's original focus highlight. Default. |
| `lavender` | Dark plum background, pink accent, lavender charts |
| `slate` | Dark blue-gray background, cyan accent, blue charts |
| `paper` | Warm light background, dark text, purple accent |

<details>
<summary>Table of contents</summary>

- [Customize a palette](#customize-a-palette)
- [Share a theme file](#share-a-theme-file)
- [Color reference](#color-reference)
- [Connect themes to your app](#connect-themes-to-your-app)
- [Apply edits live](#apply-edits-live)

</details>

## Customize a palette

Give your theme a name and override only the colors you want to change:

```text
app {
  theme: 'dusk',
  themes: {
    dusk: {
      base: 'lavender',
      colors: {
        accent: '#e7a0d6',
        focus: '#40344f',
      },
    },
  },
}
```

`base` names a built-in palette; it defaults to `terminal`. Custom names are
case-sensitive and cannot replace a built-in name. User definitions merge with
embedded definitions, so a user can override one color in an app's inline theme.

## Share a theme file

Put the palette in a JSON5 file, such as `~/.config/myr/themes/dusk.json5`:

```json5
{
  base: 'lavender',
  colors: {
    accent: '#e7a0d6',
    focus: '#40344f',
  },
}
```

Reference it from each app's user configuration:

```text
app {
  theme: 'dusk',
  themes: {
    dusk: { file: '~/.config/myr/themes/dusk.json5' },
  },
}
```

The path can be absolute, start with `~/`, or be relative to the configuration
file that declares it. Files are loaded by explicit reference; Myr does not scan
a global theme directory. A definition uses either `file` or `base`/`colors`.
To switch an inherited inline definition to a file, give the file-backed theme
a new name. Theme files cannot include other files or inherit custom themes.

Only the selected file is read. Invalid colors, unknown keys, and missing selected
files produce configuration diagnostics with source locations.

## Color reference

| Keys | What they color |
| --- | --- |
| `text`, `background` | Normal text and the whole terminal surface |
| `muted` | Supporting text, labels, and unfocused borders; also dimmed |
| `accent`, `focus` | Focused pane borders and prompts; selected-item background |
| `positive`, `negative`, `warning` | Success, errors, and warnings |
| `chart`, `busy` | Chart marks and loading spinners |
| `codeKey`, `codeString`, `codeNumber`, `codeLiteral` | JSON5 tokens when the `json5` feature is enabled |

Each color accepts:

| Value | Example |
| --- | --- |
| RGB hex | `'#e7a0d6'` |
| ANSI name | `'magenta'`, `'lightCyan'`, `'darkGray'` |
| Terminal default | `'default'` |
| Indexed terminal color | `177` or `0xb1` (0–255) |

ANSI names are `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `gray`,
`darkGray`, `lightRed`, `lightGreen`, `lightYellow`, `lightBlue`, `lightMagenta`,
`lightCyan`, and `white`.

Bold text, dim metadata, and cursor treatment remain shared interaction rules.
Themes change colors; they do not change layouts or key bindings.

## Connect themes to your app

After [resolving configuration](configuration.md), keep its theme in your app:

```rust
let theme = configuration.theme(std::env::var_os("NO_COLOR").is_none());
```

Return it from `terminal::Application::theme` so the runner paints the entire
screen, including space outside panes. Pass the same theme to pane rendering:

```rust
fn theme(&self) -> myr::theme::Theme {
    self.theme
}
```

Custom widgets receive the theme in `widget::View`. Use its semantic roles instead
of assigning colors directly:

```rust
frame.render_widget(
    myr::ratatui::widgets::Paragraph::new(
        view.theme.line("Connected", myr::theme::Role::Positive),
    ),
    view.area,
);
```

An app without configuration can use
`Theme::builtin(BuiltinTheme::Paper, color)` or construct a `Palette` and call
`Theme::from_palette`. If you own the terminal loop, call
`theme.background(frame, frame.area())` before drawing.

> [!NOTE]
> Pass `false` for `color` when `NO_COLOR` is present. Monochrome keeps the shared
> bold/dim hierarchy and black-on-white cursor, ignoring palette colors.
> Reusable files require Myr's `layout-config` feature; Rust palettes do not.

## Apply edits live

`ConfigWatcher` watches the user configuration **and the selected theme file**.
Changing either produces a validated configuration through the same reload path.
Your app applies the new theme alongside its other settings; invalid edits leave
its last good configuration in place.

On a successful update:

1. Obtain `configuration.theme(current_theme.color)`.
2. Rebuild cached styled content, such as highlighted JSON5 lines or table columns
   whose formatters captured the previous theme.
3. Publish the new configuration and theme together, then redraw.

Keep models, selection, filters, form drafts, and navigation history intact. The
[layout example](../../examples/layout/reload.rs) demonstrates this, including
retained screens. Rendering a theme never initiates data loading or navigation.

The [Myr LSP](../../../../docs/lsp.md) completes theme names and color-role keys in
`.myr` settings. With an application catalog, validation also checks the selected
file. Standalone theme files use ordinary JSON5 editor support.
