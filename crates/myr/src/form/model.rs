use super::{Field, Form, FormSession, SubmissionMode};
use crate::{button::Button, focus::PaneId};
use std::collections::BTreeMap;

/// A single-line field bound to a string in the application's model.
pub struct TextField<T> {
    id: PaneId,
    label: String,
    access: fn(&mut T) -> &mut String,
}

impl<T> TextField<T> {
    /// Use a stable field ID and a selector such as `|profile| &mut profile.name`.
    /// Each selector should return a distinct string without modifying the model.
    pub fn new(id: &'static str, access: fn(&mut T) -> &mut String) -> Self {
        Self {
            id: PaneId(id),
            label: id.into(),
            access,
        }
    }

    /// Override the displayed label, which defaults to the field ID.
    /// When chaining this call, specify the model type in `TextField::<Profile>::new`.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
}

/// An independent draft of selected string fields in a clonable model.
pub struct ModelForm<T> {
    /// Access the underlying session for field-level operations.
    pub session: FormSession,
    bindings: BTreeMap<PaneId, fn(&mut T) -> &mut String>,
}

impl<T> crate::Widget for ModelForm<T> {
    type Settings = <FormSession as crate::Widget>::Settings;
    type Message = <FormSession as crate::Widget>::Message;

    crate::__myr_forward_widget!(self => self.session);

    fn configure(&mut self, settings: &Self::Settings) {
        self.session.configure(settings);
    }
}

#[cfg(feature = "layout-config")]
impl<T> crate::widget::PaneWidget for ModelForm<T> {
    fn pane_spec(&self, id: PaneId) -> crate::layout::PaneSpec {
        self.session.pane_spec(id)
    }
}

impl<T: Clone> ModelForm<T> {
    /// Open a draft in declaration order with an `[ apply ]` button bound to `a`.
    /// Supply at least one field. IDs must be unique, nonempty, free of control
    /// characters and surrounding whitespace, and distinct from `apply`.
    pub fn new<const N: usize>(model: &T, fields: [TextField<T>; N]) -> Result<Self, String> {
        let mut snapshot = model.clone();
        let mut inputs = Vec::with_capacity(N);
        let mut bindings = BTreeMap::new();
        for TextField { id, label, access } in fields {
            let name = id.0;
            if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
                return Err(format!("Invalid form field ID {name:?}"));
            }
            inputs.push(Field::new(id, label, access(&mut snapshot).as_str()));
            bindings.insert(id, access);
        }
        let apply = PaneId("apply");
        let key = 'a';
        let form = Form::new(inputs)?.with_submit(Button::new(apply, "apply", key)?)?;
        let session = FormSession::new(form, apply, key)?.with_host_commands();
        Ok(Self { session, bindings })
    }

    /// Apply every bound field to a clone of the current model and let the host
    /// validate and persist it. On error the model and draft baseline stay intact.
    pub fn apply(
        &mut self,
        model: &mut T,
        commit: impl FnOnce(&T) -> Result<(), String>,
    ) -> Result<(), String> {
        let submission = self
            .session
            .prepare_submission(SubmissionMode::All)
            .map_err(|error| error.to_string())?;
        if submission.values.len() != self.bindings.len() {
            return Err("Form fields no longer match the model bindings".into());
        }
        let mut candidate = model.clone();
        for (id, value) in submission.values {
            let access = self
                .bindings
                .get(&id)
                .ok_or_else(|| format!("No model binding for form field {:?}", id.0))?;
            *access(&mut candidate) = value;
        }
        commit(&candidate)?;
        *model = candidate;
        self.session.form.mark_saved();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{event::KeyCode, form::SUBMIT, keys::Action, widget::Outcome};
    use std::time::Instant;

    const NAME: PaneId = PaneId("name");
    const TEAM: PaneId = PaneId("team");

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct Profile {
        name: String,
        team: String,
        revision: u32,
    }

    fn draft(profile: &Profile) -> ModelForm<Profile> {
        ModelForm::new(
            profile,
            [
                TextField::<Profile>::new("team", |profile| &mut profile.team).label("Team name"),
                TextField::new("name", |profile| &mut profile.name),
            ],
        )
        .unwrap()
    }

    #[test]
    fn fields_keep_declaration_order_and_use_the_host_command_session() {
        let mut session = draft(&Profile::default()).session;
        assert_eq!(session.focus.context().pane, TEAM);
        assert_eq!(session.form.fields[0].label, "Team name");
        assert_eq!(session.form.fields[1].label, "name");
        assert_eq!(session.action(Action::Commands, 1), Outcome::Ignored);
        assert_eq!(
            session.key(KeyCode::Char('a').into(), Instant::now()),
            Some(SUBMIT)
        );
        session.focus.focus(PaneId("apply"));
        assert_eq!(session.action(Action::Accept, 1), Outcome::Message(SUBMIT));
    }

    #[test]
    fn failed_commit_keeps_the_draft_for_retry_against_the_latest_model() {
        let mut profile = Profile {
            name: "Ada".into(),
            team: "Blue".into(),
            revision: 1,
        };
        let mut draft = draft(&profile);
        assert_eq!(draft.session.form.value(NAME), Some("Ada"));
        draft.session.form.set_value(NAME, "  Sam  ").unwrap();
        draft.session.form.set_value(TEAM, "").unwrap();
        let before = profile.clone();
        let result = draft.apply(&mut profile, |candidate| {
            assert_eq!(candidate.name, "  Sam  ");
            assert!(candidate.team.is_empty());
            Err("Save failed".into())
        });
        assert_eq!(result, Err("Save failed".into()));
        assert_eq!(profile, before);
        assert!(draft.session.is_dirty());
        assert_eq!(draft.session.form.original_value(TEAM), Some("Blue"));

        profile.revision += 1;
        let mut saved = None;
        draft
            .apply(&mut profile, |candidate| {
                saved = Some(candidate.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(saved.as_ref(), Some(&profile));
        assert_eq!(profile.revision, 2);
        assert_eq!(profile.name, "  Sam  ");
        assert!(profile.team.is_empty());
        assert!(!draft.session.is_dirty());
        assert_eq!(draft.session.form.original_value(NAME), Some("  Sam  "));
    }

    #[test]
    fn unfinished_editor_work_blocks_commit() {
        use crate::{
            Widget,
            form::{FormSettings, SubmissionError},
        };

        let mut profile = Profile::default();
        let mut draft = draft(&profile);
        draft.session.configure(&FormSettings {
            editor_enabled: true,
            ..Default::default()
        });
        draft.session.edit_with("unused-editor");
        let commit = |_: &Profile| panic!("unfinished draft reached commit");
        assert_eq!(
            draft.apply(&mut profile, commit),
            Err(SubmissionError::EditorActive.to_string())
        );
        draft
            .session
            .editor_finished(Err(std::io::Error::other("cancelled")));
        assert_eq!(
            draft.apply(&mut profile, commit),
            Err(SubmissionError::EditorDraftPending.to_string())
        );
        assert!(draft.session.is_dirty());
    }

    #[test]
    fn invalid_fields_are_rejected_before_committing() {
        let mut profile = Profile::default();
        let field = |id| TextField::new(id, |profile: &mut Profile| &mut profile.name);
        assert!(ModelForm::new(&profile, []).is_err());
        assert!(ModelForm::new(&profile, [field("name"), field("name")]).is_err());
        for id in ["", " ", " name", "team\nid", "apply"] {
            assert!(ModelForm::new(&profile, [field(id)]).is_err());
        }

        let mut draft = draft(&profile);
        draft.session.form = Form::new(vec![
            Field::new(NAME, "Name", "Changed"),
            Field::new(PaneId("other"), "Other", ""),
        ])
        .unwrap();
        assert!(
            draft
                .apply(&mut profile, |_| panic!("invalid binding"))
                .is_err()
        );
        assert_eq!(profile, Profile::default());
    }
}
