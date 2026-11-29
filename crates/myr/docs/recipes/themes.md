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

- [Preview themes in the app](#preview-themes-in-the-app)
- [Customize a palette](#customize-a-palette)
- [Share a theme file](#share-a-theme-file)
- [Color reference](#color-reference)
- [Connect themes to your app](#connect-themes-to-your-app)
- [Apply edits live](#apply-edits-live)

</details>

## Preview themes in the app

In apps that expose Myr's `:theme` command, run it to open a **floating theme
picker**. The layout playground and API workbench both include it.

| Input | Result |
| --- | --- |
| `j` / `k`, arrows, or `Ctrl-j` / `Ctrl-k` | Focus a theme and preview it across the app |
| Click a row | Focus and preview that theme; keep the picker open |
| `/` | Filter built-in and configured custom names |
| `Enter` | Save the selected theme and close the picker |
| `Esc` | Close the picker and restore its opening theme |

While filtering, Enter accepts the filter and Esc cancels it; press again to
accept or close the picker. An unavailable custom file shows an error and keeps
the last valid preview. Fix the file and reopen the picker to try again.

With a user config path, the examples save `app.theme` when you accept a choice,
so it is selected on the next launch. Previewing and cancelling never write to the
file. Other settings and comments are preserved. A save error stays in the picker
so you can retry or cancel. Without a user config path, choices last for the session.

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

Configuration resolution reads only the selected file. Opening the picker loads
all configured choices once. Invalid colors, unknown keys, and missing selected
files produce configuration diagnostics with source locations. An unavailable
unselected file stays in the picker as an error entry.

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

### Add the floating picker

Register `myr::theme::theme_action()` in your command catalog and application help.
When its action arrives, construct the shared widget from the current configuration:

```rust
use myr::theme::{ThemePicker, ThemeSelection};

let picker = ThemePicker::new(
    configuration.theme_choices(theme.color),
    ThemeSelection { name: current_name.to_owned(), theme },
)?;
```

`configuration.theme_choices` loads file-backed palettes before the widget opens;
the widget itself performs no I/O. For a Rust-only app,
`ThemeChoice::builtins(color)` supplies the four built-in choices.

- Draw it with `picker.render_floating(frame, active_theme)`, or place it using
  the ordinary `Pane`/`Widget` APIs.
- Route keys, paste, and mouse events to its `Widget::event` while it is open.
- On `ThemePickerResult::Preview`, apply `result.selection()` and refresh cached
  styling immediately. Keep the picker open and retain all view state.
- On `Accept`, call `application.save_theme(&user_path, &result.selection().name)`.
  It validates the latest file and atomically updates only `app.theme`. It creates
  a missing file, preserves comments and other settings, and rejects concurrent
  changes detected before writing. Apply the returned configuration, then close.
  On failure, call `picker.set_error(error.to_string())` and keep the picker open.
- On `Cancel`, apply the exact opening snapshot and close without writing.

The host supplies its user config path and performs the save; the widget stays
independent of I/O. An app running without user configuration can keep the choice
for the session. Keep all preview changes in memory.
The [layout example](../../examples/layout/themes.rs) shows command routing,
preview application, and restoration without adding history entries.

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
