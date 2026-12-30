use super::Form;
use crate::{
    editor::{Editor, OpenMode, Request},
    layout::{Options, WidgetSettings},
};
use std::{io, process::ExitStatus};

/// What happens when the host calls `FormSession::open`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormOpen {
    /// Start in the form. This is the default.
    #[default]
    Form,
    /// Request the external JSON editor on entry if editor integration is enabled.
    Editor,
}
/// Settings for editing a form’s draft as JSON in an external editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormSettings {
    /// Enables `e` and `:edit` for the form. Defaults to `false`.
    pub editor_enabled: bool,
    /// Entry behavior applied by `FormSession::open`. Defaults to `FormOpen::Form`.
    pub open: FormOpen,
    /// How to launch the external editor. Defaults to `OpenMode::Auto`.
    pub mode: OpenMode,
}
impl FormSettings {
    /// Register on a form pane; app and user `.myr` layers use the same contract.
    pub fn layout_settings() -> WidgetSettings {
        const ENTRY: &[(&str, FormOpen)] =
            &[("form", FormOpen::Form), ("editor", FormOpen::Editor)];
        const MODES: &[(&str, OpenMode)] = &[
            ("auto", OpenMode::Auto),
            ("suspend", OpenMode::Suspend),
            ("zellij", OpenMode::Zellij),
            ("rex", OpenMode::Rex),
        ];
        let settings = WidgetSettings::new(
            Options::object([(
                "editor",
                Options::object([
                    ("enabled", false.into()),
                    ("open", "form".into()),
                    ("mode", "auto".into()),
                ]),
            )]),
            |values| {
                values.only(&["editor"])?;
                let editor = values.get("editor")?;
                editor.only(&["enabled", "open", "mode"])?;
                Ok(Self {
                    editor_enabled: editor.get("enabled")?.boolean()?.value,
                    open: editor.get("open")?.choice(ENTRY)?.value,
                    mode: editor.get("mode")?.choice(MODES)?.value,
                })
            },
        );
        #[cfg(feature = "layout-config")]
        let settings = {
            use crate::layout::catalog::{Kind, Setting};
            settings.with_catalog_settings([
                Setting::new("editor", Kind::Object, "External editor settings"),
                Setting::new("enabled", Kind::Boolean, "Allow editing the form as JSON")
                    .under("editor"),
                Setting::choice("open", ENTRY, "Where to start editing the form").under("editor"),
                Setting::choice("mode", MODES, "How to launch the external editor").under("editor"),
            ])
        };
        settings
    }
}
impl Form {
    /// Stable field IDs map to strings. Untouched mixed fields are `null`; `""` explicitly clears.
    pub fn json(&self) -> serde_json::Value {
        self.fields
            .iter()
            .map(|field| {
                (
                    field.id.0.to_owned(),
                    if field.unresolved() {
                        serde_json::Value::Null
                    } else {
                        serde_json::Value::String(field.input.value().to_owned())
                    },
                )
            })
            .collect()
    }
    /// Validate all keys and select choices before changing any field. Domain validation stays with the app.
    pub fn apply_json(&mut self, value: &serde_json::Value) -> Result<(), String> {
        let object = value.as_object().ok_or("Form JSON must be an object")?;
        if object.len() != self.fields.len()
            || self.fields.iter().any(|f| !object.contains_key(f.id.0))
        {
            return Err("Form JSON must contain exactly the form's field IDs".into());
        }
        for field in &self.fields {
            if object[field.id.0].is_null() && field.mixed {
                continue;
            }
            let value = object[field.id.0].as_str().ok_or_else(|| {
                format!(
                    "{} must be a string (null is only valid for mixed fields)",
                    field.id.0
                )
            })?;
            if !field.input.accepts(value) {
                return Err(format!(
                    "{value} is not an available choice for {}",
                    field.id.0
                ));
            }
        }
        for field in &mut self.fields {
            if let Some(value) = object[field.id.0].as_str() {
                if field.input.value() == value && !field.unresolved() {
                    continue;
                }
                field.input.set(value);
                field.assigned = true;
            } else {
                field.input.set(&field.original);
                field.assigned = false;
            }
        }
        Ok(())
    }
}
struct Draft {
    editor: Editor,
    baseline: serde_json::Value,
}
#[derive(Default)]
pub(super) struct FormEditor {
    pub settings: FormSettings,
    draft: Option<Draft>,
    request: Option<Request>,
    pub active: bool,
    pub error: Option<String>,
}
impl FormEditor {
    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }
    pub fn discard(&mut self) {
        if !self.active {
            self.draft = None;
            self.error = None;
        }
    }
    pub fn begin(&mut self, form: &Form, command: &str) -> io::Result<()> {
        if !self.settings.editor_enabled {
            return Err(io::Error::other(
                "Editor integration is disabled for this form",
            ));
        }
        if self.active {
            return Err(io::Error::other("This form's editor is already open"));
        }
        if self.draft.is_none() {
            let baseline = form.json();
            let text = serde_json::to_string_pretty(&baseline).map_err(io::Error::other)?;
            self.draft = Some(Draft {
                editor: Editor::new("form.json", text + "\n")?,
                baseline,
            });
        }
        let command = self.draft.as_mut().unwrap().editor.prepare_with(command)?;
        let mut request = Request::from_environment(command);
        request.mode = self.settings.mode;
        self.request = Some(request);
        self.active = true;
        self.error = None;
        Ok(())
    }
    pub fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }
    pub fn finish(&mut self, form: &mut Form, result: io::Result<ExitStatus>) {
        self.active = false;
        self.request = None;
        let Some(draft) = &mut self.draft else {
            return;
        };
        let result = draft
            .editor
            .complete(result)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                let value = serde_json::from_str(draft.editor.text()).map_err(|e| e.to_string())?;
                if form.json() != draft.baseline {
                    return Err(
                        "Form changed while the editor was open; discard this edit and retry"
                            .into(),
                    );
                }
                form.apply_json(&value)
            });
        match result {
            Ok(()) => {
                self.draft = None;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!(
                    "{error}. Draft kept: e to retry, :discardEdit to discard."
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Widget,
        button::Button,
        focus::PaneId,
        form::{Field, FormSession, SelectInput, SelectOption, SubmissionError, SubmissionMode},
        interaction::InputDispatcher,
        keys::Keymap,
        widget::WidgetRef,
    };
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    fn form() -> FormSession {
        FormSession::new(
            Form::new(vec![
                Field::new(PaneId("name"), "Name", "before"),
                Field::select(
                    PaneId("kind"),
                    "Kind",
                    SelectInput::new(
                        vec![
                            SelectOption::new("a", "Alpha"),
                            SelectOption::new("b", "Beta"),
                        ],
                        "a",
                    )
                    .unwrap(),
                ),
            ])
            .unwrap()
            .with_submit(Button::new(PaneId("save"), "save", 's').unwrap())
            .unwrap(),
            PaneId("save"),
            's',
        )
        .unwrap()
    }
    #[test]
    fn form_json_validates_atomically_and_leaves_saving_to_host() {
        let mut session = form();
        for value in [
            serde_json::json!({"name":"changed","kind":"missing"}),
            serde_json::json!({"name":"changed"}),
            serde_json::json!({"name":7,"kind":"a"}),
        ] {
            assert!(session.form.apply_json(&value).is_err());
            assert_eq!(session.form.value(PaneId("name")), Some("before"));
            assert!(!session.form.is_dirty());
        }
        session
            .form
            .apply_json(&serde_json::json!({"name":"after\nsecond line","kind":"b"}))
            .unwrap();
        assert_eq!(session.form.value(PaneId("kind")), Some("b"));
        assert!(session.form.is_dirty());
    }
    #[test]
    fn editor_settings_validate_and_configure_without_replacing_draft() {
        let contract = FormSettings::layout_settings();
        let mut session = form();
        let decoded = contract.resolve(contract.defaults.clone()).unwrap();
        decoded.configure(&mut session).unwrap();
        assert!(!session.commands().iter().any(|c| c.name == "edit"));
        let values = Options::object([(
            "editor",
            Options::object([
                ("enabled", true.into()),
                ("open", "editor".into()),
                ("mode", "suspend".into()),
            ]),
        )]);
        let resolved = contract.resolve(values).unwrap();
        resolved.configure(&mut session).unwrap();
        assert_eq!(
            resolved.get::<FormSettings>().unwrap().open,
            FormOpen::Editor
        );
        assert_eq!(session.form.value(PaneId("name")), Some("before"));
        assert!(session.commands().iter().any(|c| c.name == "edit"));
        assert!(
            session.take_editor_request().is_none(),
            "Config reload must not launch an editor"
        );
        let bad = Options::object([(
            "editor",
            Options::object([
                ("enabled", true.into()),
                ("open", "typo".into()),
                ("mode", "auto".into()),
            ]),
        )]);
        assert!(contract.resolve(bad).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn editor_returns_to_captured_widget_and_recovers_invalid_draft() {
        let mut session = form();
        session.configure(&FormSettings {
            editor_enabled: true,
            ..Default::default()
        });
        session.edit_with("unused-editor");
        let mut dispatcher = InputDispatcher::new(Keymap::new(vec![]).unwrap());
        let owner = PaneId("origin");
        let request = dispatcher
            .take_editor_request(
                owner,
                &mut WidgetRef::retained(&mut session, std::convert::identity),
            )
            .unwrap();
        let path = std::path::PathBuf::from(request.command.get_args().last().unwrap());
        for mode in [SubmissionMode::All, SubmissionMode::Changes] {
            assert_eq!(
                session.prepare_submission(mode),
                Err(SubmissionError::EditorActive)
            );
        }
        std::fs::write(&path, "not JSON").unwrap();
        dispatcher.editor_finished(Ok(ExitStatus::from_raw(0)), |id| {
            assert_eq!(id, owner);
            WidgetRef::retained(&mut session, std::convert::identity)
        });
        assert!(dispatcher.editor_owner().is_none());
        assert!(session.editor_error().unwrap().contains("Draft kept"));
        assert!(session.is_dirty());
        assert!(session.has_editor_draft());
        for mode in [SubmissionMode::All, SubmissionMode::Changes] {
            assert_eq!(
                session.prepare_submission(mode),
                Err(SubmissionError::EditorDraftPending)
            );
        }
        session
            .focus
            .set_area(PaneId("save"), ratatui::layout::Rect::new(0, 0, 12, 1));
        assert_eq!(
            session.mouse(crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
                column: 1,
                row: 0,
                modifiers: crossterm::event::KeyModifiers::NONE,
            }),
            None
        );
        for action in [
            crate::keys::Action::Save,
            crate::keys::Action::SaveClose,
            crate::keys::Action::Custom("submit"),
        ] {
            assert_eq!(session.action(action, 1), crate::widget::Outcome::Handled);
        }
        assert_eq!(session.form.value(PaneId("name")), Some("before"));
        session.edit_with("unused-editor");
        let request = session.take_editor_request().unwrap();
        assert_eq!(request.command.get_args().last().unwrap(), path.as_os_str());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not JSON");
        std::fs::write(&path, r#"{"name":"edited","kind":"b"}"#).unwrap();
        session.editor_finished(Ok(ExitStatus::from_raw(0)));
        assert!(session.editor_error().is_none());
        assert!(session.form.is_dirty());
        assert_eq!(session.form.value(PaneId("name")), Some("edited"));
        assert_eq!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .values()
                .collect::<Vec<_>>(),
            [(PaneId("name"), "edited"), (PaneId("kind"), "b")]
        );
        assert!(session.form.is_dirty());
        assert!(!path.exists());
    }
    #[cfg(unix)]
    #[test]
    fn failed_editor_exit_and_concurrent_form_change_never_apply() {
        let mut session = form();
        session.configure(&FormSettings {
            editor_enabled: true,
            ..Default::default()
        });
        session.edit_with("unused-editor");
        let request = session.take_editor_request().unwrap();
        let path = std::path::PathBuf::from(request.command.get_args().last().unwrap());
        std::fs::write(&path, r#"{"name":"edited","kind":"b"}"#).unwrap();
        session.editor_finished(Ok(ExitStatus::from_raw(1 << 8)));
        assert_eq!(
            session.prepare_submission(SubmissionMode::All),
            Err(SubmissionError::EditorDraftPending)
        );
        assert_eq!(session.form.value(PaneId("name")), Some("before"));
        session.edit_with("unused-editor");
        session.take_editor_request();
        session
            .form
            .input_mut(PaneId("name"))
            .unwrap()
            .set("concurrent");
        session.editor_finished(Ok(ExitStatus::from_raw(0)));
        assert_eq!(session.form.value(PaneId("name")), Some("concurrent"));
        assert!(session.editor_error().unwrap().contains("Form changed"));
        session.action(crate::keys::Action::Custom("discardFormEdit"), 1);
        assert!(session.editor_error().is_none());
        assert!(!path.exists());
        assert!(!session.has_editor_draft());
        assert_eq!(
            session
                .prepare_submission(SubmissionMode::Changes)
                .unwrap()
                .values()
                .collect::<Vec<_>>(),
            [(PaneId("name"), "concurrent")]
        );
        assert_eq!(
            session.action(crate::keys::Action::Save, 1),
            crate::widget::Outcome::Message(crate::keys::Action::Save)
        );
    }
}
