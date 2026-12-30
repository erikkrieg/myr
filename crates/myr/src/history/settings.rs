use crate::{input_area::InputPlacement, layout::WidgetSettings};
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
        crate::input_area::filter_settings(|filter_enabled, input| Self {
            filter_enabled,
            input,
        })
    }
}
