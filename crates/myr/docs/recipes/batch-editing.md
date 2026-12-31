# Edit selected records with one form

[Documentation](../guide.md) / How-to

Use a `FormSession` for both single-record and batch drafts. Myr tracks field
changes. Your app selects records, validates the resulting values, and saves them.

<details>
<summary>Table of contents</summary>

- [Capture the selection](#capture-the-selection)
- [Populate shared and mixed fields](#populate-shared-and-mixed-fields)
- [Validate and save a patch](#validate-and-save-a-patch)
- [Edit the same draft as JSON](#edit-the-same-draft-as-json)

</details>

## Capture the selection

Take `table.session.picker.rows.action_targets()` when opening the editor. This
returns stable IDs: explicit marks and visual ranges take precedence over the
cursor, including marked rows hidden by a filter. Show the target count in the
editor so the user can see the scope of the change.

Keep those IDs until save or cancel. Moving the table cursor must not retarget an
open draft.

## Populate shared and mixed fields

Put a shared value in the input. If the selected records have different values,
call `.mixed()` on that field:

```rust
use myr::{focus::PaneId, form::{Field, Form}};

let form = Form::new(vec![
    Field::new(PaneId("project"), "project", "").mixed(),
    Field::new(PaneId("owner"), "owner", "Sam"),
]).unwrap();
assert_eq!(form.value(PaneId("project")), None);
assert_eq!(form.value(PaneId("owner")), Some("Sam"));
assert_eq!(form.changes().count(), 0);
```

Mixed fields display **Mixed values — unchanged**. This is a placeholder, not a
select option. Select inputs still contain only the app's actual choices.

| User action | Draft result |
| --- | --- |
| Leave a field alone | No update for that field |
| Tab through a mixed select on **Leave unchanged** | Keep each record's value |
| Choose a select option and accept | Set that value on every target |
| Edit text | Set that text on every target |
| `:clear` on a text field | Set an empty string on every target |
| `:resetField` | Restore the opening shared or mixed value |
| Open a select, move, then press Escape | Retain the previous value |

The form marks changed labels with `*`. `:clear` is also available for a select
when it accepts an empty value. For programmatic changes, use `set_value(id, value)`;
this distinguishes deliberately clearing a mixed field from leaving it untouched.

## Validate and save a patch

On `Action::Save`, `Action::SaveClose`, or the submit intent:

1. Call `session.prepare_submission(SubmissionMode::Changes)`. On error, keep the
   form open for correction; do not save previously extracted values.
2. Read `submission.values()` — `(PaneId, &str)` pairs — and validate each target's
   proposed result in the app. An empty string is an explicit clear.
3. Persist the complete batch. On failure, retain both the draft and original data.
4. Update app-owned records, then call `form.mark_saved()`.
5. Close the editor for SaveClose/submit, or leave it open for Save.

| Submission mode | Use when | Values |
| --- | --- | --- |
| `Changes` | Updating existing records | Changed fields only; untouched mixed fields are omitted |
| `All` | Creating a record from form defaults | Every field, including unchanged defaults; unresolved mixed fields return an error |

Use this same preparation call for saves initiated by a quit confirmation or other
app action. Both modes reject an active external editor or a retained editor draft.
Preparation returns an owned snapshot and leaves focus, values and dirty state
unchanged. The snapshot stays unchanged if the user later edits the form. For
background saves, the app must check that the persisted snapshot still matches the
current draft before marking that draft saved.

`mark_saved` resets applied baselines and keeps untouched mixed fields mixed. It
does not write records or run validation. `:w` and `:wq` are supplied by
`FormSession`, which emits the save intent.

## Edit the same draft as JSON

Enable the form pane's editor settings as described in
[form input](../reference/interaction.md). A mixed draft opens as:

```json
{
  "owner": "Sam",
  "project": null
}
```

`null` retains the mixed value; a string replaces it, including `""` to clear.
A shared field remains a string. All field IDs are required, and Myr validates
keys and select choices before changing any field. Domain validation and saving
still run in the app after returning from the editor.

Use `FormSession::is_dirty()` when asking whether to discard work. It includes a
retained invalid editor draft as well as changed fields. Save actions are consumed
while an editor draft remains unresolved. `prepare_submission` applies the same
readiness check to app-initiated saves. On an editor-draft error, return to the form
for retry or `:discardEdit`.
