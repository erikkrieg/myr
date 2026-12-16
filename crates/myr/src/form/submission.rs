use crate::focus::PaneId;
use std::fmt;

/// Which draft fields an application intends to submit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmissionMode {
    /// Every field, including unchanged defaults. Unresolved mixed fields are an error.
    All,
    /// Only changed fields. Untouched mixed fields are omitted; explicit empty strings remain.
    Changes,
}

/// An owned snapshot; subsequent edits do not change these values.
/// Validation, persistence and acknowledging a successful save remain app-owned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submission {
    pub(super) values: Vec<(PaneId, String)>,
}
impl Submission {
    /// Stable field IDs and strings, in form order. Includes empty strings and whitespace as entered.
    pub fn values(&self) -> impl ExactSizeIterator<Item = (PaneId, &str)> {
        self.values.iter().map(|(id, value)| (*id, value.as_str()))
    }
    /// Returns `true` if the snapshot contains no fields. An explicit clear
    /// counts as a field even when its value is `""`.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Form state that prevents preparing a submission; these are not domain validation errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmissionError {
    /// The external editor still owns an unfinished draft.
    EditorActive,
    /// An editor draft remains after a failed launch, exit, parse or application to the form.
    EditorDraftPending,
    /// `All` was requested while this field still represents differing source values.
    MixedField(PaneId),
}
impl fmt::Display for SubmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EditorActive => f.write_str("Finish the active JSON editor before saving"),
            Self::EditorDraftPending => {
                f.write_str("Finish the JSON edit or use :discardEdit before saving")
            }
            Self::MixedField(id) => write!(
                f,
                "Choose a value for mixed field '{}' before submitting all fields",
                id.0
            ),
        }
    }
}
impl std::error::Error for SubmissionError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        button::Button,
        form::{Field, Form, FormSession, SelectInput, SelectOption},
    };
    const TITLE: PaneId = PaneId("title");
    const NOTES: PaneId = PaneId("notes");
    const STATUS: PaneId = PaneId("status");
    const PROJECT: PaneId = PaneId("project");
    fn session(fields: Vec<Field>) -> FormSession {
        let save = PaneId("save");
        FormSession::new(
            Form::new(fields)
                .unwrap()
                .with_submit(Button::new(save, "save", 's').unwrap())
                .unwrap(),
            save,
            's',
        )
        .unwrap()
    }
    #[test]
    fn all_includes_defaults_and_whitespace_without_acknowledging_or_validating() {
        let mut session = session(vec![
            Field::new(TITLE, "Title", "Default"),
            Field::textarea(NOTES, "Notes", "\nFirst\n\n  Second\n\n", 3),
            Field::new(PROJECT, "Project", ""),
        ]);
        assert!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .is_empty()
        );
        let all = session.prepare_submission(SubmissionMode::All).unwrap();
        assert_eq!(
            all.values().collect::<Vec<_>>(),
            [
                (TITLE, "Default"),
                (NOTES, "\nFirst\n\n  Second\n\n"),
                (PROJECT, "")
            ]
        );
        assert!(!session.is_dirty());
        session.form.set_value(TITLE, "").unwrap();
        let changes = session.prepare_submission(SubmissionMode::Changes).unwrap();
        assert_eq!(changes.values().collect::<Vec<_>>(), [(TITLE, "")]);
        assert!(session.is_dirty());
        session.form.set_value(TITLE, "Later").unwrap();
        assert_eq!(all.values().next(), Some((TITLE, "Default")));
        assert_eq!(changes.values().next(), Some((TITLE, "")));
        session.form.mark_saved();
        assert!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn filtered_pastes_leave_mixed_fields_unassigned() {
        let mut session = session(vec![
            Field::new(TITLE, "Title", "").mixed(),
            Field::textarea(NOTES, "Notes", "", 3).mixed(),
        ]);
        session.form.insert(TITLE, "\t");
        session.form.insert(NOTES, "\t");
        let changes = session.prepare_submission(SubmissionMode::Changes).unwrap();
        assert!(changes.is_empty());
        assert!(!session.is_dirty());
        assert_eq!(session.form.value(TITLE), None);
        assert_eq!(session.form.value(NOTES), None);

        session.form.set_value(TITLE, "").unwrap();
        session.form.insert(TITLE, "\t");
        session.form.insert(NOTES, "\t\r\n");
        let changes = session.prepare_submission(SubmissionMode::Changes).unwrap();
        assert_eq!(
            changes.values().collect::<Vec<_>>(),
            [(TITLE, ""), (NOTES, "\n")]
        );
    }
    #[test]
    fn changes_distinguish_unresolved_mixed_fields_from_explicit_clears() {
        let mut session = session(vec![
            Field::new(TITLE, "Title", "Shared"),
            Field::select(
                STATUS,
                "Status",
                SelectInput::new(
                    vec![
                        SelectOption::new("todo", "Todo"),
                        SelectOption::new("done", "Done"),
                    ],
                    "todo",
                )
                .unwrap(),
            )
            .mixed(),
            Field::new(PROJECT, "Project", "").mixed(),
        ]);
        assert!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            session.prepare_submission(SubmissionMode::All),
            Err(SubmissionError::MixedField(STATUS))
        );
        session.form.begin_edit(STATUS);
        assert_eq!(
            session.prepare_submission(SubmissionMode::All),
            Err(SubmissionError::MixedField(STATUS))
        );
        assert!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .is_empty()
        );
        session.form.accept(STATUS);
        session.form.set_value(PROJECT, "").unwrap();
        assert_eq!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .values()
                .collect::<Vec<_>>(),
            [(STATUS, "todo"), (PROJECT, "")]
        );
        assert_eq!(
            session
                .prepare_submission(SubmissionMode::All)
                .unwrap()
                .values()
                .collect::<Vec<_>>(),
            [(TITLE, "Shared"), (STATUS, "todo"), (PROJECT, "")]
        );
        session.form.reset_field(PROJECT);
        assert_eq!(
            session.prepare_submission(SubmissionMode::All),
            Err(SubmissionError::MixedField(PROJECT))
        );
        assert_eq!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .values()
                .collect::<Vec<_>>(),
            [(STATUS, "todo")]
        );
    }
}
