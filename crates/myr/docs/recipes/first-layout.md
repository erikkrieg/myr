# Customize the starter pane

[Documentation](../guide.md) / Recipes / Pane configuration

**Change a pane's appearance while the editor is running.** Start with
the profile editor from [Your first Myr app](../getting-started.md).
From the project directory run `cargo run -- --config ui.myr`.

## Change the frame

Save this override in `ui.myr` beside `Cargo.toml`.

```text
pane profile {
  title: 'contact card',
  border: false,
}
```

The outer border disappears. The fields, keyboard controls and saved values
stay in place. Change `border` to `true` and save again. The frame now says
**contact card**. Keep `profile` as the pane ID in the file and in Rust.

## How the file reaches the UI

`App::widget` registers the form's pane ID, minimum size and settings. With one
widget the default screen is equivalent to `screen home [profile]`. Additional
widgets share that row. To rearrange them, add a [grid](../layout.md#grids)
that uses the registered IDs.

To ship a different default with the app, create `src/app.myr` and add
`.layout(include_str!("app.myr"))` after `.widget(...)` in `src/main.rs`.
Use the same pane declaration. Rust embeds this file at build time.
User overrides still load at runtime and take precedence.

The [team directory](../tutorials/directory.md) shows an embedded layout
and two panes. For custom widgets, [describe the settings they accept](../concepts/widgets-and-panes.md#settings-belong-to-the-widget-contract).
For completion and diagnostics, set up [Neovim](../../../../docs/neovim.md).
