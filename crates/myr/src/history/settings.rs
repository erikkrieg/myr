use crate::{
    input_area::{InputPlacement, InputScope},
    layout::{Options, WidgetSettings},
};
#[derive(Clone, Copy, Debug)]
pub struct HistorySettings {
    pub filter_enabled: bool,
    pub input: InputPlacement,
}
impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            filter_enabled: true,
            input: InputPlacement::bottom_border(),
        }
    }
}
impl HistorySettings {
    pub fn registration() -> WidgetSettings {
        WidgetSettings::new(
            Options::object([
                (
                    "filter",
                    Options::object([("enable", true.into()), ("location", "pane".into())]),
                ),
                ("input", "bottomBorder".into()),
            ]),
            |values| {
                values.only(&["filter", "input"])?;
                let filter = values.get("filter")?;
                filter.only(&["enable", "location"])?;
                Ok(Self {
                    filter_enabled: filter.get("enable")?.boolean()?.value,
                    input: InputPlacement {
                        scope: filter
                            .get("location")?
                            .choice(&[("pane", InputScope::Pane), ("screen", InputScope::Screen)])?
                            .value,
                        presentation: crate::input_area::input_presentation(values.get("input")?)?,
                    },
                })
            },
        )
    }
}
