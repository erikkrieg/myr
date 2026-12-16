//! Calendar ranges with explicit reference context; no clock, I/O or UI state.
mod parse;
use chrono::Datelike;
pub use chrono::{NaiveDate as Date, Weekday};
pub use parse::resolve;

/// Calendar settings for resolving relative dates and omitted years.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// Date used for relative expressions such as `yesterday` and `this month`.
    pub today: Date,
    /// Year for calendar terms when neither end of the range specifies one.
    pub reference_year: i32,
    /// First day of the week for `this week` and `last week`.
    pub week_start: Weekday,
}
impl Context {
    /// Uses the year of `today` as the reference year and starts weeks on Monday.
    pub fn new(today: Date) -> Self {
        Self {
            today,
            reference_year: today.year(),
            week_start: Weekday::Mon,
        }
    }
}

/// An inclusive range of calendar dates. The default covers all history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range {
    /// First included date, or `None` for no lower bound.
    pub from: Option<Date>,
    /// Last included date, or `None` for no upper bound.
    pub to: Option<Date>,
}
impl Range {
    /// Builds an inclusive range. Use `None` for either open end.
    /// Rejects reversed bounds and dates outside years `0001`–`9999`.
    pub fn new(from: Option<Date>, to: Option<Date>) -> Result<Self, String> {
        if from
            .into_iter()
            .chain(to)
            .any(|d| !(1..=9999).contains(&d.year()))
        {
            return Err("Dates must be within years 0001–9999".into());
        }
        if from.zip(to).is_some_and(|(a, b)| a > b) {
            return Err("Start is after end; specify both years for a cross-year range".into());
        }
        Ok(Self { from, to })
    }
    /// Parses two `YYYY-MM-DD` bounds, treating a start of `0001-01-01` and
    /// an end of `9999-12-31` as open. Rejects invalid dates and reversed bounds.
    pub fn from_report_bounds(from: &str, to: &str) -> Result<Self, String> {
        let from = date(from)?;
        let to = date(to)?;
        Self::new(
            (from != date("0001-01-01")?).then_some(from),
            (to != date("9999-12-31")?).then_some(to),
        )
    }
    /// Formats the range for display, using `All history` when both ends are open.
    pub fn label(self) -> String {
        match (self.from, self.to) {
            (None, None) => "All history".into(),
            (Some(a), Some(b)) if a == b => a.to_string(),
            (Some(a), Some(b)) => format!("{a} → {b}"),
            (Some(a), None) => format!("{a} onward"),
            (None, Some(b)) => format!("Through {b}"),
        }
    }
    /// Formats the range for `resolve` using explicit dates so the bounds stay
    /// fixed when the reference date changes.
    pub fn expression(self) -> String {
        match (self.from, self.to) {
            (None, None) => "all".into(),
            (Some(a), Some(b)) => format!("{a} ... {b}"),
            (Some(a), None) => format!(">= {a}"),
            (None, Some(b)) => format!("<= {b}"),
        }
    }
    /// Boundary strings for report APIs whose date columns use four-digit ISO years.
    pub fn report_bounds(self) -> (String, String) {
        (
            self.from
                .map(|d| d.to_string())
                .unwrap_or_else(|| "0001-01-01".into()),
            self.to
                .map(|d| d.to_string())
                .unwrap_or_else(|| "9999-12-31".into()),
        )
    }
}

/// Parses a calendar date in exactly `YYYY-MM-DD` format. Rejects invalid dates,
/// year zero and surrounding whitespace.
pub fn date(input: &str) -> Result<Date, String> {
    if input.len() != 10
        || input.as_bytes()[4] != b'-'
        || input.as_bytes()[7] != b'-'
        || input
            .bytes()
            .enumerate()
            .any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
    {
        return Err("Use a valid date in YYYY-MM-DD format".into());
    }
    let value = Date::parse_from_str(input, "%Y-%m-%d")
        .map_err(|_| "Use a valid date in YYYY-MM-DD format")?;
    Range::new(Some(value), Some(value))?;
    Ok(value)
}

#[cfg(test)]
mod tests;
