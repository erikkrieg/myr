use super::PaneWidget;
use crate::{
    choice::{ChoiceDialog, ChoiceSettings, MultiChoice},
    file_browser::FileBrowser,
    focus::{Kind, PaneId},
    form::{FormSession, FormSettings},
    help::HelpPane,
    history::HistoryPane,
    interaction::CommandDialog,
    layout::PaneSpec,
    logs::LogPane,
    render::Size,
    table::{SelectionTable, TableWidget},
    text::{TextLine, TextView},
};

impl PaneWidget for FormSession {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        PaneSpec::new(id, Kind::Input, Size::new(20, 7))
            .with_settings(FormSettings::layout_settings())
    }

    fn prepare_pane(&mut self) {
        self.use_host_commands();
    }
}

impl<Id: Ord + Clone> PaneWidget for TableWidget<Id> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        // Leave room for one data row, the controls and the pane borders.
        let height = self.session.table.height_for_rows(1).saturating_add(3);
        PaneSpec::new(id, Kind::Rows, Size::new(20, height))
            .with_settings(self.options().filter_sort_settings())
    }
}

impl<Id: Ord + Clone> PaneWidget for SelectionTable<Id> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        TableWidget::pane_spec(self, id)
    }
}

impl<L: TextLine> PaneWidget for TextView<'_, L> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        PaneSpec::new(id, Kind::Display, Size::new(16, 4))
            .with_settings(self.settings.layout_settings())
    }
}

fn choices(id: PaneId) -> PaneSpec {
    PaneSpec::new(id, Kind::List, Size::new(16, 6)).with_settings(ChoiceSettings::registration())
}

impl<Id: Ord + Clone> PaneWidget for ChoiceDialog<Id> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        choices(id)
    }
}

impl<Id: Ord + Clone> PaneWidget for MultiChoice<'_, Id> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        choices(id)
    }
}

impl PaneWidget for FileBrowser {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        choices(id)
    }
}

impl PaneWidget for LogPane {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        Self::spec(id.0, id)
    }
}

impl<Id: Ord + Clone> PaneWidget for HistoryPane<Id> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        Self::spec(id.0, id)
    }
}

impl PaneWidget for HelpPane {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        Self::spec(id.0, id)
    }
}

impl PaneWidget for CommandDialog<()> {
    fn pane_spec(&self, id: PaneId) -> PaneSpec {
        Self::spec(id.0, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Widget,
        button::Button,
        focus::Mode,
        form::{Field, Form},
        keys::Action,
        layout::{self, PaneCatalog},
        picker::Item,
        scroll::ScrollState,
        table::{Column, TableModel, TableOptions},
        widget::Outcome,
    };

    fn configure<W: PaneWidget>(widget: &mut W, kind: Kind, input: &str)
    where
        W::Settings: 'static,
    {
        let id = PaneId("content");
        let spec = widget.pane_spec(id);
        assert_eq!(spec.kind, kind);
        let panes = PaneCatalog::new(vec![spec]).unwrap();
        let app = layout::parse("app.myr", "screen main [content]")
            .unwrap()
            .application(&panes)
            .unwrap();
        let user = layout::parse("ui.myr", input).unwrap();
        let config = app.resolve(&user.overrides).unwrap();
        let screen = config.screen("main").unwrap();
        widget.configure(screen.prepare_widget(id, widget).unwrap());
    }

    #[test]
    fn form_delegates_commands_only_after_preparation() {
        let name = PaneId("name");
        let save = PaneId("save");
        let form = Form::new(vec![Field::new(name, "Name", "")])
            .unwrap()
            .with_submit(Button::new(save, "save", 's').unwrap())
            .unwrap();
        let mut session = FormSession::new(form, save, 's').unwrap();
        session.form.set_value(name, "Draft").unwrap();
        configure(
            &mut session,
            Kind::Input,
            "pane content { editor: { enabled: true } }",
        );
        assert!(session.commands().iter().any(|c| c.name == "edit"));
        assert_eq!(session.action(Action::Commands, 1), Outcome::Handled);
        assert_eq!(session.mode(), Mode::Command);
        session.action(Action::Escape, 1);

        session.prepare_pane();
        assert_eq!(session.action(Action::Commands, 1), Outcome::Ignored);
        assert_eq!(session.mode(), Mode::Normal);
        assert_eq!(session.form.value(name), Some("Draft"));
    }

    fn cities() -> TableModel<u8> {
        TableModel::new(
            vec![Column::text("City", |city: &&str| city.to_string().into()).unsortable()],
            [(Item::new(1, "Oslo", ""), "Oslo")],
        )
        .unwrap()
    }

    #[test]
    fn table_overrides_preserve_the_other_interaction_options() {
        let mut table = cities().widget();
        let options = TableOptions {
            filtering: false,
            sorting: false,
            multi_select: false,
            activate: true,
            ..Default::default()
        };
        table.configure(&options);
        configure(&mut table, Kind::Rows, "");
        assert_eq!(table.options(), options);
        let mut selection = table.with_selection_events();
        configure(
            &mut selection,
            Kind::Rows,
            "pane content { filtering: true }",
        );
        assert_eq!(
            selection.options(),
            TableOptions {
                filtering: true,
                ..options
            }
        );
    }

    #[test]
    fn choice_views_share_the_filter_contract() {
        let id = PaneId("content");
        let mut dialog = ChoiceDialog::from_model(id, "City", &cities());
        let allows_filter = |dialog: &ChoiceDialog<u8>| {
            dialog
                .bindings(id)
                .iter()
                .any(|b| b.action == Action::Filter)
        };
        configure(&mut dialog, Kind::List, "");
        assert!(allows_filter(&dialog));
        configure(
            &mut dialog.multi_select(),
            Kind::List,
            "pane content { filter: { enable: false } }",
        );
        assert!(!allows_filter(&dialog));
    }

    #[test]
    fn text_preserves_the_configured_wrap_default() {
        let mut scroll = ScrollState::default();
        let mut text = TextView::new(&[], &mut scroll);
        text.settings.wrap = false;
        configure(&mut text, Kind::Display, "");
        assert!(!text.settings.wrap);
        configure(&mut text, Kind::Display, "pane content { wrap: true }");
        assert!(text.settings.wrap);
    }
}
