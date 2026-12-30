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

A **screen** is a destination. Its **panes** give space and focus to
**widgets**. The application decides what the widgets show and what to do
when someone interacts with them.

![Screen anatomy: a screen contains panes, each pane frames a widget, and application data stays outside the layout.](../../../docs/assets/screen-anatomy.svg)

*Illustration of screen, pane and widget ownership.*

## Follow one interaction

Imagine a document browser with a list on the left and a preview on the right.

1. You press <kbd>j</kbd>. The list widget moves its current row.
2. The app uses that row's stable document ID to update the preview.
3. You press <kbd>Enter</kbd>. The app asks the router to visit that document's screen.
4. You open an edit form. The form holds a draft. An [unsaved changes prompt](reference/interaction.md#confirm-an-application-decision)
   can hold the action that would leave it. The app decides how to save and when to continue.

The list, preview and editor can share one document model. Two lists can
even [share a table projection](reference/tables.md#share-a-model-between-views)
while keeping independent filters and scroll positions.

## What owns what?

| Concept | Think of it as… | Owns |
| --- | --- | --- |
| **Widget** | The content you interact with | Presentation, input behavior, local view state, typed settings |
| **Pane** | A frame around a widget | Placement, title, border, controls, footer, focus integration |
| **Screen** | A destination you can visit | Layout and available panes. A visit pairs a route with its view state. |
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

In this app, Esc requests the parent after local cancellation. If you open
Document 19 from Document 18, these actions take you to different places.

| Action | Result |
| --- | --- |
| <kbd>Esc</kbd> after local cancellation | Visit **Documents**, the logical parent |
| Back, or select Document 18 in `:history` | Restore the **Document 18 visit**, including its view state |
| Close a floating editor | Return focus to the originating pane within the same visit |

A record route carries its ID, which survives a title change.
[Navigation and history](concepts/navigation.md) explains when to restore
a visit and how to protect its draft.

## Panes and composition

The document list can fill a narrow screen while the preview opens on
demand. Resizing or opening a float changes the arrangement without adding
a history entry. A [pane selector](concepts/widgets-and-panes.md#compose-different-widget-types)
gives Myr the widget for each content pane.

- Use `WidgetRef::retained` for the same table across draws and events.
- Use `WidgetRef::view` for a fresh preview or a different form per record.
  Myr applies the pane's settings each time it selects that view.

[`PaneControls`](recipes/input-routing.md#route-a-configured-screen) borrows
those widgets for input, Help and drawing. [`draw_screen`](concepts/widgets-and-panes.md#share-the-rendering-loop)
fits the panes between the app's header and footer and handles resize guidance.

For a [configured app](recipes/configuration.md#start-a-configured-screen),
`AppSession` holds settings, utilities, pane placement and
[errors](recipes/input-routing.md#show-an-application-error). Keep its
`ScreenSession` for a screen or switch layouts without history. To retain
visits, [start with a router](recipes/configuration.md#start-with-a-router).
`AppSession::navigate` checks the destination widgets before committing
history, layout, focus and bindings together.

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

[Loading, cancellation and saving](concepts/background-work.md)

## Where configuration fits

Rust declares which panes and settings exist. A widget that draws a table
internally exposes column options only if its settings include them.

Myr merges [embedded defaults and user overrides](layout.md) and checks the
result before publishing it. `startScreen` applies only at startup.
[Themes](recipes/themes.md) and pane settings can change live. The app can
[stage changes for inactive visits](recipes/configuration.md#reload-a-configured-application)
before accepting a reload. A [scoped edit](recipes/editing-config.md) writes
only the changes back to the user file.

## Before changing a boundary

- Keep shared models and pending work alive when a pane closes or a visit ends.
- Route new visits through the router. Keep floating focus out of history.
- Let widgets emit intent. Let the app validate and perform I/O.
- Check the complete configuration before applying it. Preserve drafts
  and selection across presentation changes.

See the [workspace boundaries](../../../docs/architecture.md) and
[focused checks](../../../docs/testing.md).
