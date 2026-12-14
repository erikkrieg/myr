use super::*;
use myr::widget::{Event, Outcome};

impl App {
    pub fn open_themes(&mut self) {
        let picker = ThemePicker::new(
            self.config.theme_choices(self.theme.color),
            ThemeSelection {
                name: self.theme_name.clone(),
                theme: self.theme,
            },
        )
        .expect("Active theme is in the resolved catalog");
        self.keys.reset();
        self.overlay = Some(Overlay::Themes(Box::new(picker)));
    }
    pub fn theme_event(&mut self, event: Event) {
        let Some(Overlay::Themes(picker)) = &mut self.overlay else {
            return;
        };
        let Outcome::Message(result) = picker.event(event, Instant::now()) else {
            return;
        };
        #[cfg(feature = "layout-config")]
        if matches!(result, myr::theme::ThemePickerResult::Accept(_))
            && let Some(reload) = &mut self.reload
        {
            if let Err(error) = reload
                .application
                .save_theme(&reload.path, &result.selection().name)
            {
                picker.set_error(error.to_string());
                return;
            }
            reload.refresh_after_theme_save();
        }
        let selection = result.selection();
        let visits: Vec<_> = self.router.history().map(|visit| visit.id).collect();
        for id in visits {
            let page = &mut self.router.screen_mut(id).unwrap().state;
            page.table = table(selection.theme)
                .with_layout(
                    page.layout
                        .pane(TABLE)
                        .unwrap()
                        .widget
                        .get::<TableSettings>()
                        .unwrap(),
                )
                .expect("Only palette colors changed; table settings remain valid");
        }
        self.theme = selection.theme;
        self.theme_name = selection.name.clone();
        if result.finished() {
            self.overlay = None;
            self.keys.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::theme::BuiltinTheme;

    fn preview_paper(app: &mut App) {
        app.theme_event(Event::Action(Action::Filter, 1));
        app.theme_event(Event::Paste("paper".into()));
        app.theme_event(Event::Action(Action::Accept, 1));
        assert_eq!(app.theme_name, "paper");
        assert_eq!(app.theme.palette(), BuiltinTheme::Paper.palette());
        assert!(matches!(app.overlay, Some(Overlay::Themes(_))));
    }

    #[test]
    fn previews_and_cancel_preserve_retained_views_and_help_lists_the_command() {
        let (panes, screens) = definitions();
        let config = ApplicationDefinition::new(panes, screens)
            .with_app_settings(options::app_settings())
            .resolve(&Overrides::default())
            .unwrap();
        let mut app = App::new(config).unwrap();
        let opening_theme = app.theme;
        let visit = app.router.current_id();
        let page = &mut app.router.current_mut().state;
        page.picker.query = TextInput::new("Sample");
        page.picker.refresh();
        page.picker.rows.select(&30);
        page.note = myr::input::TextArea::new("Draft");
        app.action(Action::Custom("theme"));
        preview_paper(&mut app);
        app.theme_event(Event::Action(Action::Escape, 1));
        assert_eq!(app.theme_name, "terminal");
        assert_eq!(app.theme, opening_theme);
        assert!(app.overlay.is_none());
        assert_eq!(app.router.current_id(), visit);
        let page = &app.router.current().state;
        assert_eq!(page.picker.rows.current(), Some(&30));
        assert_eq!(page.picker.query.value(), "Sample");
        assert_eq!(page.note.value(), "Draft");
        app.open_themes();
        preview_paper(&mut app);
        app.theme_event(Event::Action(Action::Accept, 1));
        assert_eq!(app.theme_name, "paper");
        assert!(app.overlay.is_none());
        app.open_themes();
        let Some(Overlay::Themes(picker)) = &app.overlay else {
            panic!()
        };
        assert_eq!(picker.selected(), Some("paper"));
        assert!(app.commands().entries().iter().any(|c| c.name == "theme"));
        assert!(
            app.help_content()
                .lines(app.theme, 100)
                .iter()
                .any(|l| l.to_string().contains(":theme"))
        );
    }
}
