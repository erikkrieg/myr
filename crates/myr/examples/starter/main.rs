use myr::{
    App,
    form::{ModelForm, TextField},
};

#[derive(Clone)]
struct Profile {
    name: String,
    team: String,
}

struct Editor {
    saved: Profile,
    draft: ModelForm<Profile>,
}

fn validate(profile: &Profile) -> Result<(), String> {
    if profile.name.trim().is_empty() {
        return Err("A name is required".into());
    }
    Ok(())
}

fn editor() -> Result<App<Editor>, String> {
    let saved = Profile {
        name: "Ada".into(),
        team: "platform".into(),
    };
    let draft = ModelForm::new(
        &saved,
        [
            TextField::new("name", |p| &mut p.name),
            TextField::new("team", |p| &mut p.team),
        ],
    )?;

    Ok(App::new("hello-myr", Editor { saved, draft })
        .widget("profile", |app| &mut app.draft)
        .on_save(|app| app.draft.apply(&mut app.saved, validate))
        .status(|app| format!("Saved: {} · {}", app.saved.name, app.saved.team)))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    editor()?.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::{event::KeyCode, render::Surface, terminal::Application, widget::Event};

    fn screen(app: &mut impl Application, width: u16) -> String {
        let mut terminal = Surface::new(width, 16);
        terminal.draw(|frame| app.draw(frame));
        terminal.text()
    }

    fn start() -> impl Application {
        let mut app = editor().unwrap().build(None).unwrap();
        app.initialize().unwrap();
        let output = screen(&mut app, 80);
        assert!(output.contains("Saved: Ada · platform"), "{output}");
        app
    }

    fn keys(app: &mut impl Application, text: &str) {
        for c in text.chars() {
            let key = match c {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '\x1b' => KeyCode::Esc,
                _ => KeyCode::Char(c),
            };
            app.input(Event::Key(key.into()));
        }
    }

    #[test]
    fn hints_follow_the_editing_mode() {
        let mut app = start();
        let normal = screen(&mut app, 80);
        assert!(
            normal.contains("i edit") && normal.contains("a save"),
            "{normal}"
        );
        keys(&mut app, "i");
        let editing = screen(&mut app, 60);
        assert!(
            editing.contains("Esc finish editing") && !editing.contains("a save"),
            "{editing}"
        );
    }

    #[test]
    fn quit_commands_do_not_save_and_write_quit_saves_before_closing() {
        for command in [":q\n", ":quit\n", ":qui\t\n", ":wq\n"] {
            let mut app = start();
            keys(&mut app, "jiX\x1b");
            let draft = screen(&mut app, 80);
            assert!(draft.contains('X'), "{draft}");
            keys(&mut app, command);
            let output = screen(&mut app, 80);
            assert!(app.finished(), "{command}\n{output}");
            assert_eq!(
                output.contains("Saved: Ada · platformX"),
                command == ":wq\n",
                "{output}"
            );
        }
    }

    #[test]
    fn invalid_write_quit_keeps_the_draft_open_for_correction() {
        let mut app = start();
        keys(&mut app, "i");
        app.input(Event::Key(myr::event::KeyEvent::new(
            KeyCode::Char('u'),
            myr::event::KeyModifiers::CONTROL,
        )));
        keys(&mut app, "\x1b:wq\n");
        let output = screen(&mut app, 80);
        assert!(
            !app.finished() && output.contains("A name is required"),
            "{output}"
        );
        keys(&mut app, "iBo\x1ba");
        let output = screen(&mut app, 80);
        assert!(output.contains("Saved: Bo · platform"), "{output}");
    }

    #[test]
    fn starter_handles_small_terminals_and_exports_its_form_settings() {
        let mut app = start();
        let output = screen(&mut app, 10);
        assert!(output.contains("Need 20×8"), "{output}");
        let catalog = editor()
            .unwrap()
            .definition()
            .unwrap()
            .tooling_catalog("hello-myr")
            .unwrap();
        assert!(catalog.pane("profile").is_some());
        assert!(catalog.to_json().unwrap().contains("editor"));
    }
}
