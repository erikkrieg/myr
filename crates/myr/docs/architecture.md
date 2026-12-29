# Understand Myr

[Documentation](guide.md) / Concepts

<details>
<summary>Table of contents</summary>

- [Follow one interaction](#follow-one-interaction)
- [What owns what?](#what-owns-what)
- [Navigation and history](#navigation-and-history)
- [Panes and composition](#panes-and-composition)
- [Data arrives through the app](#data-arrives-through-the-app)
- [Where configuration fits](#where-configuration-fits)
- [Before changing a boundary](#before-changing-a-boundary)

</details>

A Myr app has **screens** to visit, **panes** to arrange, and **widgets** to use.
Myr provides shared controls, interaction modes and theme roles so moving
between apps feels familiar. An app supplies data, overrides conventions
where needed and decides when an action can proceed.

![Screen anatomy: a screen contains panes, each pane frames a widget, and application data stays outside the layout.](../../../docs/assets/screen-anatomy.svg)

*Illustration, not a screenshot. Colors identify concepts; they do not prescribe an app theme.*

## Follow one interaction

Imagine a document browser with a list on the left and a preview on the right.

1. You press <kbd>j</kbd>. The list widget moves its current row.
2. The app uses that row's stable document ID to update the preview.
3. You press <kbd>Enter</kbd>. The app asks the router to visit that document's screen.
4. You open an edit form. The form holds a draft. An [unsaved changes prompt](reference/interaction.md#confirm-an-application-decision)
   can hold the action that would leave it. The app decides how to save and when to continue.

The list, preview, and editor can share one document model. Moving a widget into a
floating pane changes its placement, not who owns that model.

## What owns what?

| Concept | Think of it as… | Owns |
| --- | --- | --- |
| **Widget** | The content you interact with | Presentation, input behavior, local view state, typed settings |
| **Pane** | A frame around a widget | Placement, title, border, controls, footer, focus integration |
| **Screen** | A destination you can visit | A route paired with retained presentation state |
| **Router** | The record of your visits | Navigation and history, including restoration of view state |
| **Application** | The meaning behind the UI | Models, background work, validation, saving, action policy |

> [!TIP]
> Start with **one widget in one pane**. You do not need a router, live configuration,
> or a background worker to render your first screen. The [starter](getting-started.md)
> adds only what it uses.

## Navigation and history

**Parent links describe where a screen belongs. History records where you went.**

```mermaid
flowchart TB
    accTitle: Record routes and visits
    accDescr: Home opens Documents. Document 18 can open Document 19. Both documents return to Documents through the parent action.
    H[Home] -->|open| L[Documents]
    L -->|open| D[Document 18]
    D -.->|Esc: parent| L
    D -->|open related| R[Document 19]
    R -.->|Esc: parent| L
    classDef collection fill:#203647,color:#d8f5ff,stroke:#81d4fa
    classDef record fill:#302744,color:#f3e7ff,stroke:#c4a7e7
    class H,L collection
    class D,R record
```

After visiting Document 18, then Document 19:

| Action | Result |
| --- | --- |
| <kbd>Esc</kbd> after local cancellation | Visit **Documents**, the logical parent |
| Back, or select Document 18 in `:history` | Restore the **Document 18 visit**, including its view state |
| Close a floating editor | Return focus to its pane; no screen visit |

A record route carries its ID. Changing its title does not change its identity.
Navigation labels highlight only their exact destination, not an ancestor of the
current record screen.

**Continue:** [routes, parents, history, and dirty drafts →](concepts/navigation.md)

## Panes and composition

A pane can contain a framework table, a form, or an entirely app-specific widget.
The same content can appear in a fixed grid or a floating pane. Responsive layouts
may omit a pane without discarding it; a screen can also declare optional panes
with `floating: ['name']`. `PaneHost` lends that retained view a
floating focus scope; presentation changes do not create models or history visits.

[`PaneControls`](recipes/input-routing.md#route-a-configured-screen) borrows the
current screen and its widgets for drawing, focus, Help and command routing. The app
decides when a pane is available and what to do with a widget message.
`terminal::ConfiguredApplication` uses those same borrows to implement
`Application`. One `AppSession` keeps configuration, utilities, pane placement
and the latest [application error](recipes/input-routing.md#show-an-application-error)
across visits. [`AppSession::start`](recipes/configuration.md#start-a-configured-screen)
creates that session and the first `ScreenSession` together.
An app without history can use [`AppSession::switch_screen`](recipes/configuration.md#start-a-configured-screen)
to change layouts while keeping the same runtime and input policies.
[`AppSession::start_with_router`](recipes/configuration.md#start-with-a-router)
moves the router into a `RoutedSession`. One operation, `AppSession::navigate`,
changes the history cursor, layout, focus and bindings after checking the
destination's widgets. Apps can update a retained visit with `state_mut(id)`
without changing its route. The app supplies its header and footer content.
[`draw_screen`](concepts/widgets-and-panes.md#share-the-rendering-loop) fits the panes
between them and shows resize guidance when needed. The app retains its
screen state, history and data.
The [runner](recipes/configuration.md#reload-a-configured-application) checks
the screen and widgets before publishing a configuration. The app can
validate its own constraints and stage updates to inactive visits.

```text
Screen
├── documents pane → Table widget
├── preview pane   → custom Preview widget
└── help pane      → HelpPane widget (fixed or floating)
```

`.myr` settings configure the contract the app exposes. Using a `Table` inside a
custom widget does **not** automatically expose column configuration.

**Continue:** [widgets, pane registration, and settings →](concepts/widgets-and-panes.md)

## Data arrives through the app

```mermaid
sequenceDiagram
    accTitle: Accepting the latest result
    accDescr: The application requests data and keeps the old view visible. It checks the request ID before showing a result.
    participant W as Widget / view
    participant A as Application
    participant S as Service / worker
    W->>A: Request a refresh
    A->>S: Start a read with a request ID
    Note over W: Show loading status and keep old data
    S-->>A: Result + request ID
    A->>A: Is this still the current request?
    A-->>W: Update presentation if accepted
```

> [!IMPORTANT]
> Request identity answers **“is this result still wanted?”** It does not prove
> the data is fresh, cancel a worker, or roll back a write. Those are app concerns.

**Continue:** [loading, cancellation, and saving →](concepts/background-work.md)

## Where configuration fits

**Embedded app defaults + user overrides → validated layout and settings.**
Rust binds that result to real widgets. Configuration does not create models,
start queries, or replace the router. The `app` block holds application settings;
`startScreen` selects the first visit only. [Theme settings](recipes/themes.md)
select a shared palette, including reusable files and live changes. Hosts apply
custom settings through their own typed contracts and choose their live-reload policy.

- [Read and write `.myr`](layout.md)
- [Apply live user configuration](recipes/configuration.md)
- [Edit a scoped buffer and sync only changes](recipes/editing-config.md)
- [See the language/runtime crate boundary](../../../docs/architecture.md)

## Before changing a boundary

- Keep model state outside pane and visit lifetimes. Panes and visits can
  [share a table projection](reference/tables.md#share-a-model-between-views)
  and follow an app-owned selected ID while keeping their own viewports.
- Route all new screen visits through the router; keep floating focus out of history.
- Let widgets emit intent; let the app validate and perform I/O.
- Validate a complete configuration before publishing it.
- Preserve drafts and selection when changing presentation settings.

See [focused verification](../../../docs/testing.md) for how to check a change.
