//! Calendar ranges with explicit reference context; no clock, I/O or UI state.
mod parse;
use chrono::Datelike;
pub use chrono::{NaiveDate as Date, Weekday};
pub use parse::resolve;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub today: Date,
    pub reference_year: i32,
    pub week_start: Weekday,
}
impl Context {
    pub fn new(today: Date) -> Self {
        Self {
            today,
            reference_year: today.year(),
            week_start: Weekday::Mon,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range {
    pub from: Option<Date>,
    pub to: Option<Date>,
}
impl Range {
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
    pub fn from_report_bounds(from: &str, to: &str) -> Result<Self, String> {
        let from = date(from)?;
        let to = date(to)?;
        Self::new(
            (from != date("0001-01-01")?).then_some(from),
            (to != date("9999-12-31")?).then_some(to),
        )
    }
    pub fn label(self) -> String {
        match (self.from, self.to) {
            (None, None) => "All history".into(),
            (Some(a), Some(b)) if a == b => a.to_string(),
            (Some(a), Some(b)) => format!("{a} → {b}"),
            (Some(a), None) => format!("{a} onward"),
            (None, Some(b)) => format!("Through {b}"),
        }
    }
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
