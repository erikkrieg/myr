# Recovering configuration drafts

Hosts opt in with `ConfigEditor::with_recovery(private_directory)`. Choose a
dedicated directory separate from the configuration file. On first use it must
be absent or empty. Myr creates it with mode 0700 on Unix and pairs a unique
marker in `session.lock` with the directory and version 2 `state.json`. Keep
the lock file in place between sessions. The editable draft is `ui.myr`.
The layout playground uses `ui.myr-draft` beside its user layout file.
No recovery files are created until an edit command is used.

The same scoped command reopens a draft after restart, including invalid edits.
Myr checks the scope, writable destination and the path and resolved target
of the shared preferences file. If any differ, the draft stays in place.
Restore the original paths and scope to finish the edit. After saving a copy,
`:discardConfig` can remove the draft and metadata. Valid changes already
synchronized to the user file remain in place.
`ConfigEditor::recovery_path()` lets the host display a retained-draft notice.
An OS lock prevents a second Myr session from editing or discarding that draft.
If the editor fails to start, fix the editor command and retry the same scope.
The draft stays available and Myr skips the final save. An editor that actually
exits with an error status can still have made valid saves.

A floating editor and its launcher can both return 126 or 127. Myr keeps
the draft and skips the final sync in either case. Check the draft before
retrying, even if the editor window appeared. Earlier live saves remain
in effect.

The metadata retains the original user file and effective buffer baseline.
Synchronization compares edited values against that baseline and validates the
result before saving. Myr checks the destination again before replacement and
refuses to overwrite a detected change. The recovery lock does not serialize
independent writers to the destination. On conflict, copy your edits, inspect the
new user configuration, discard the stale draft, and reopen to get a fresh baseline.
A save journal recovers a commit interrupted between writing the user file and
updating the baseline. This protects app-crash recovery; it does not promise a
transaction across filesystem failures or machine power loss.

An external editor can outlive the app: its file remains writable after app exit.
Close that editor before reopening or discarding the retained draft in another
app instance. The app lock cannot detect an unrelated editor holding the file.

## Rescue a draft without trusted metadata

Myr refuses to overwrite or discard an unmarked, incomplete, mismatched or
older recovery set. This includes version 1 drafts and directories with
only an empty `session.lock`. If Myr cannot identify a draft safely, the
editor may have no recovery path to show. Locate the dedicated directory
configured by your host. Close any editors and copy any draft you find
to a new private file.
Keep the original files intact. Choose a fresh recovery directory or move
the dedicated draft directory aside. Reopen the same scope and transfer the
wanted changes from the copy into the new buffer. A scoped draft can omit
unrelated settings, so replacing the whole configuration with it can lose data.
Keep both copies private and out of source control.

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
