mod people;

use myr::{
    App, Widget,
    focus::{Kind, PaneId},
    form::FormSettings,
    keys::Action,
    layout::PaneSpec,
    render::{Frame, Paragraph, Size},
    widget::{View, WidgetRef},
};
use people::Directory;

const DETAILS: PaneId = PaneId("details");

fn directory() -> Result<App<Directory>, String> {
    let details = PaneSpec::new(DETAILS, Kind::Input, Size::new(26, 9))
        .with_settings(FormSettings::layout_settings());
    Ok(App::new("directory", Directory::new()?)
        .map_widget("people", |app| &mut app.table, |_| Action::FocusPane(DETAILS))
        .pane(details, |app| match app.current_note() {
            Some(note) => WidgetRef::view(note, std::convert::identity),
            None => WidgetRef::view(NoSelection, std::convert::identity),
        })
        .layout(include_str!("app.myr"))
        .on_save(|app| {
            let note = app.current_note().ok_or("Choose a person first")?;
            note.form.mark_saved();
            Ok(())
        }))
}

struct NoSelection;

impl Widget for NoSelection {
    type Message = Action;
    type Settings = FormSettings;

    fn configure(&mut self, _: &FormSettings) {}

    fn render(&mut self, frame: &mut Frame, view: View) {
        frame.render_widget(Paragraph::new("No matching person"), view.area);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    directory()?.run()
}
