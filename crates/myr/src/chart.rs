//! Draw charts and compact bars inside a pane.

pub use ratatui::{
    symbols::Marker,
    widgets::{Axis, Bar, BarChart, BarGroup, Chart, Dataset, GraphType, Sparkline},
};

/// Render a clamped, fractional-width bar. Positive values occupy at least one eighth-cell.
pub fn fraction_bar(fraction: f64, width: u16) -> String {
    if !fraction.is_finite() || fraction <= 0.0 || width == 0 {
        return String::new();
    }
    let eighths = ((fraction.clamp(0.0, 1.0) * f64::from(width) * 8.0) as usize).max(1);
    format!(
        "{}{}",
        "█".repeat(eighths / 8),
        ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"][eighths % 8]
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn bars_clamp_and_keep_small_positive_values_visible() {
        for (fraction, expected) in [
            (0.0, ""),
            (-1.0, ""),
            (f64::NAN, ""),
            (0.001, "▏"),
            (0.5, "██"),
            (1.1, "████"),
        ] {
            assert_eq!(super::fraction_bar(fraction, 4), expected);
        }
        assert_eq!(super::fraction_bar(1.0, 0), "");
    }
}
