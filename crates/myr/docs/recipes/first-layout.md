# Customize the starter pane

[Documentation](../guide.md) / Recipes / Pane configuration

**Change a pane's appearance without changing its widget.** Start with the
profile editor from [Your first Myr app](../getting-started.md), which already
enables `layout-config` and embeds `src/app.myr`.

## Change the frame

Replace `src/app.myr` with:

```text
pane profile {
  title: 'contact card',
  border: false,
}
screen home [profile]
```

Run `cargo run` again. The form now has no surrounding border. Its fields, mode
indicator, and saved-value footer still work. Set `border` back to `true` to
restore the frame, with **contact card** as its title.

| Value | Change it when… |
| --- | --- |
| `profile` | You are renaming the pane in both the Rust catalog and the layout file |
| `title` | You want a different visible label |
| `border` | You want to show or hide the pane's frame |
| `[profile]` | You want to change the screen arrangement |

Keep the stable pane name when changing its appearance. Adding a name to the
grid requires registering that pane and supplying its widget in Rust first.
See [grid syntax](../layout.md#grids) for larger arrangements.

## How the file reaches the UI

The starter's `PaneCatalog` registers the pane's ID, minimum size, and settings
contract. `parse(...).application(&catalog)` validates the embedded file against
that catalog. `resolve` produces a screen whose targets place the form and whose
pane settings supply the title and border to `Presentation`.

The file does not instantiate a form or own its data. `FormSession` handles input
and draft state; the application handles the save action. Custom widgets can
[define their own JSON5 settings](../concepts/widgets-and-panes.md#settings-belong-to-the-widget-contract).

> [!NOTE]
> `include_str!` embeds app defaults at compile time. Changing them requires a
> rebuild. User overrides are separate files loaded at runtime.

Next, [add user configuration and live reload](configuration.md), or learn
[settings and precedence](../layout.md). For completion and diagnostics in
`.myr` files, set up [Neovim](../../../../docs/neovim.md).
