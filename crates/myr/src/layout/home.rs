use super::{
    ApplicationDefinition, Error, GridSpec, LayoutSpec, PaneCatalog, PaneSpec, ScreenSpec,
};
use crate::focus::PaneId;

impl ApplicationDefinition {
    pub(crate) const HELP: PaneId = PaneId("help");
    pub(crate) const COMMANDS: PaneId = PaneId("commands");

    /// Create a customizable `home` screen with one row of content panes in
    /// registration order. A single pane fills the available area. Help and
    /// Commands start as closed floats alongside the framework pickers.
    ///
    /// Requires at least one content pane. [`PaneCatalog::with_utilities`] checks
    /// pane registrations, including conflicts with `help` and `commands`.
    /// [`Self::resolve`] applies overrides and decodes the resulting settings.
    pub fn home(panes: impl IntoIterator<Item = PaneSpec>) -> Result<Self, Error> {
        let panes: Vec<_> = panes.into_iter().collect();
        let row: Vec<_> = panes.iter().map(|pane| pane.name.value.as_str()).collect();
        let layout = LayoutSpec::new(GridSpec::rows(&[&row]));
        let catalog = PaneCatalog::with_utilities(Self::HELP, Self::COMMANDS, panes)?;
        myr_layout::Grid::validate_shape(&layout.default)?;
        let home = ScreenSpec::new("home", layout).with_floating(&[Self::HELP.0, Self::COMMANDS.0]);
        Ok(Self::new(catalog, vec![home]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        focus::Kind,
        render::{Rect, Size},
    };

    fn pane(id: &'static str) -> PaneSpec {
        PaneSpec::new(PaneId(id), Kind::Display, Size::new(1, 1))
    }

    #[test]
    fn one_content_pane_fills_the_area_and_utilities_float() {
        let app = ApplicationDefinition::home([pane("notes")]).unwrap();
        let config = app.resolve(&Default::default()).unwrap();
        let layout = config.screen("home").unwrap().layout();
        let area = Rect::new(2, 3, 81, 23);
        let targets = layout.select(area.as_size()).targets(area).unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].id, PaneId("notes"));
        assert_eq!(targets[0].area, area);
        assert_eq!(
            layout
                .floating()
                .map(|target| target.id)
                .collect::<Vec<_>>(),
            [
                PaneId("help"),
                PaneId("commands"),
                crate::theme::THEMES,
                crate::pane::PANE_CHOOSER
            ]
        );
    }

    #[test]
    fn content_uses_registered_names_and_preserves_insertion_order() {
        let mut first = pane("preview");
        first.name = "z preview".to_owned().into();
        let app = ApplicationDefinition::home([first, pane("details")]).unwrap();
        let config = app.resolve(&Default::default()).unwrap();
        let area = Rect::new(0, 0, 80, 24);
        let grid = config
            .screen("home")
            .unwrap()
            .layout()
            .select(area.as_size());
        let targets = grid.targets(area).unwrap();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].id, PaneId("preview"));
        assert_eq!(targets[0].area, Rect::new(0, 0, 40, 24));
        assert_eq!(targets[1].id, PaneId("details"));
        assert_eq!(targets[1].area, Rect::new(40, 0, 40, 24));
    }

    #[test]
    fn home_rejects_empty_content_and_conflicting_registrations() {
        assert!(ApplicationDefinition::home([]).is_err());
        let mut invalid = pane("notes");
        invalid.minimum.width = 0;
        assert!(ApplicationDefinition::home([invalid]).is_err());
        let mut alias = pane("notes");
        alias.name = "other".to_owned().into();
        assert!(ApplicationDefinition::home([pane("notes"), alias.clone()]).is_err());
        assert!(ApplicationDefinition::home([pane("other"), alias]).is_err());
        for name in ["help", "commands", "themes", "panes", "empty"] {
            assert!(ApplicationDefinition::home([pane(name)]).is_err(), "{name}");
        }
    }

    #[cfg(feature = "layout-config")]
    #[test]
    fn user_overrides_can_replace_the_grid_and_supply_widget_settings() -> Result<(), Error> {
        use crate::layout::{WidgetSettings, parse};
        let notes = pane("notes")
            .with_settings(WidgetSettings::new(Default::default(), |values| {
                Ok(values.get("wrap")?.boolean()?.value)
            }));
        let app = ApplicationDefinition::home([notes])?;
        let user = parse(
            "user.myr",
            "pane notes {wrap:true} screen home {floating:['help']} [commands notes]",
        )?;
        let config = app.resolve(&user.overrides)?;
        let home = config.screen("home").unwrap();
        let grid = home.layout().select(Size::new(80, 24));
        assert_eq!(grid.panes().next().unwrap().id, PaneId("commands"));
        assert_eq!(
            home.pane(PaneId("notes")).unwrap().widget.get::<bool>(),
            Some(&true)
        );
        Ok(())
    }
}
