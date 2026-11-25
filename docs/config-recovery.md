# Recovering configuration drafts

Hosts opt in with `ConfigEditor::with_recovery(private_directory)`. The framework
creates that directory with mode 0700 on Unix and keeps `ui.myr`, private versioned
metadata, and an OS lock. It never chooses a home directory or persists domain data.
The layout playground uses `ui.myr-draft` beside its user layout file.
No recovery files are created until an edit command is used.

The same scoped command reopens a draft after restart, including invalid edits.
A draft for a different scope or destination is retained with an explanation;
finish it or use `:discardConfig` before changing scope. Discard removes only the
draft and metadata, not valid changes already synchronized to the user file.
`ConfigEditor::recovery_path()` lets the host display a retained-draft notice.
A second application cannot edit/discard the same recovery directory concurrently.

The metadata retains the original user file and effective buffer baseline.
Synchronization compares edited values against that baseline and validates the
result before saving. Concurrent destination changes cause a conflict, not an
overwrite. The draft remains available for copying/reconciliation; inspect the
new user configuration, discard the stale draft, and reopen to get a fresh baseline.
A save journal recovers a commit interrupted between writing the user file and
updating the baseline. This protects app-crash recovery; it does not promise a
transaction across filesystem failures or machine power loss.

An external editor can outlive the app: its file remains writable after app exit.
Close that editor before reopening or discarding the retained draft in another
app instance. The app lock cannot detect an unrelated editor holding the file.
Malformed metadata is never silently replaced. Inspect/copy `ui.myr` and use the
explicit discard command to clear it. Recovery files can contain user settings;
keep the directory private and out of source control.

## Inspecting and resetting a setting

With an exported application catalog, `myr-config explain user.myr --catalog app.json
--screen home --pane records --setting /wrap` returns the effective value, winning
layer and source. Framework `title`, `border` and `floating` fields are supported,
as are arbitrary nested widget settings. LSP hover exposes the same provenance.

In a scoped editing buffer, remove a setting to remove its override at that scope
and inherit from lower layers again. Leaving an effective value unchanged does
not pin it as an override. In the raw user file, remove the corresponding key;
explicit `null` is a value, not a reset operation. Removing a screen layout restores
all inherited layout variants; supplying a layout replaces all variants together.
