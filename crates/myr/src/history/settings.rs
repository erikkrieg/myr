use crate::{
    input_area::{InputPlacement, InputScope},
    layout::{Options, WidgetSettings},
};
/// Controls filtering and input placement in a history pane.
#[derive(Clone, Copy, Debug)]
pub struct HistorySettings {
    /// Enables new filter edits by default. Turning it off preserves an edit in progress.
    pub filter_enabled: bool,
    /// Where the filter editor appears. Defaults to the pane's bottom border.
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
    /// Supplies defaults and validation for `filter.enable`, `filter.location`, and `input`.
    /// The filter can appear in the `pane` or across the `screen`.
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
