# Your first Myr app

Inside the Myr checkout, enter `nix develop` once and run:

```sh
cargo run --locked -p myr --features layout-config --example starter
```

The starter displays a greeting in a pane. Press `q` or Escape to quit. Resize the
terminal to exercise the layout's minimum size. It uses only public APIs and
synthetic data, without user configuration or network access.

For your own crate, add `myr` from a reviewed private Git revision with the
`layout-config` feature, then copy [main.rs](../examples/starter/main.rs) and
[app.myr](../examples/starter/app.myr). Git needs access to the private repository.

The important pieces are:

1. `Greeting` implements `Widget`. It renders presentation data and has no I/O.
2. The pane catalog registers its name, identity, minimum size and settings decoder.
3. `app.myr` supplies the default title and grid. It is embedded in the binary.
4. `ApplicationDefinition::resolve` validates the whole configuration. A failed
   parse or binding returns an error before entering the terminal.
5. The app selects geometry and draws `Pane::with_widget`. `terminal::run` owns
   raw mode, redraw scheduling and terminal restoration; the app decides when to quit.

Widget state survives redraws because the host retains it. `configure` changes
presentation settings; it must preserve local interaction state. Widget messages
request host work rather than performing persistence or network calls themselves.

Add features in small steps:

- **User configuration:** read an explicit file with `layout::read`, resolve its
  overrides against the embedded application, then use `ConfigWatcher` for live
  reload. Publish only a complete valid replacement. See [layouts](layout.md).
- **Input and navigation:** use `Keymap`, `Focus`, contextual help and a typed
  `screen::Router`. The [playground](../examples/playground/main.rs) demonstrates
  each component; a pane or floating form is not a separate screen visit.
- **Forms:** retain `FormSession`, handle its save messages in your app and close
  only after success. See [forms in the guide](guide.md).
- **Background work:** the [background example](../examples/background/main.rs)
  uses request identities and host workers. A stale result must not replace the
  current model or an unsaved draft.

Keep the starter small; use the larger examples as interaction references, not
as a template that every application needs to copy.
