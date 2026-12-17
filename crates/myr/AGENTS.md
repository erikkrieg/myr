# Framework UI work

- Read `docs/architecture.md` before changing screens, navigation, commands or
  state ownership. Keep that reference aligned with the implementation.
- Screen links, record activation and goto must share the framework router.
  Use typed routes with stable model IDs; never infer identity from titles or
  select ancestor tabs for nested screens. Keep domain logic in host catalogs.
- Shift+H/J/K/L moves pane focus by default. Escape cancels locally before
  requesting the catalog's parent. In the `hl` profile, `h` requests the parent
  and `l` activates like Enter.
  Breadcrumbs use that same ancestry. History visits are separate and accessed
  through `history`/`h` commands, never inferred as a screen's parent.
- Panes are composable within screens; floating panes and focus changes do not
  add screen history. Dynamic destinations belong in goto completion, not one
  global command per record. Preserve history on failed destination loads.
- Panes own resource/request state; hosts perform I/O and apply results on the
  event loop. Keep the router free of async loading. Protect retained drafts and
  pending writes from branch replacement; refresh clean views without overwriting
  dirty drafts. Request cancellation never implies rollback of a dispatched save.
- Read `docs/ui-styling.md` before changing framework or playground appearance.
  Keep that reference aligned with agreed changes and the shared theme roles.
- Use `Role::Keybind` for key tokens in titles, headers, footers and help.
  `Theme::hint_line` composes shortcut rows; do not substitute accent or muted text.
- Keep the framework domain-independent and its components composable. The
  playground uses synthetic data and demonstrates the same public components.

- Choose the narrowest test layer using [the validation guide](../../docs/testing.md):
  direct logic tests, Buffer for isolated widgets, TestBackend for composition,
  and a selected real PTY workflow for terminal/runtime behavior. Keep all layers
  available; do not substitute Buffer assertions for terminal restoration checks.
