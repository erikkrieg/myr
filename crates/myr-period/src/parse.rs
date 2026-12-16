use super::{Context, Date, Range, date};
use chrono::{Datelike, Days, Months};
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
enum Unit {
    Year,
    Month(u32),
    Quarter(u32),
    Day(u32, u32),
}
#[derive(Clone, Copy)]
enum Term {
    Calendar(Unit, Option<i32>),
    Fixed(Range),
}
impl Term {
    fn year(self) -> Option<i32> {
        match self {
            Self::Calendar(_, year) => year,
            Self::Fixed(_) => None,
        }
    }
    fn range(self, default_year: i32) -> Result<Range> {
        let (unit, year) = match self {
            Self::Calendar(unit, year) => (unit, year.unwrap_or(default_year)),
            Self::Fixed(range) => return Ok(range),
        };
        let (from, to) = match unit {
            Unit::Year => (ymd(year, 1, 1)?, ymd(year, 12, 31)?),
            Unit::Month(m) => month_span(year, m, 1)?,
            Unit::Quarter(q) => month_span(year, (q - 1) * 3 + 1, 3)?,
            Unit::Day(m, d) => {
                let d = ymd(year, m, d)?;
                (d, d)
            }
        };
        Range::new(Some(from), Some(to))
    }
}
fn ymd(year: i32, month: u32, day: u32) -> Result<Date> {
    Date::from_ymd_opt(year, month, day).ok_or_else(|| "Invalid calendar date".into())
}
fn month_span(year: i32, month: u32, count: u32) -> Result<(Date, Date)> {
    let start = ymd(year, month, 1)?;
    let end = start
        .checked_add_months(Months::new(count))
        .and_then(|d| d.pred_opt())
        .ok_or("Date range is outside supported calendar bounds")?;
    Ok((start, end))
}
fn year(input: &str) -> Result<i32> {
    if input.len() != 4 || !input.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Use a four-digit year".into());
    }
    input
        .parse()
        .ok()
        .filter(|y| (1..=9999).contains(y))
        .ok_or_else(|| "Year must be 0001–9999".into())
}
fn month(input: &str) -> Option<u32> {
    [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ]
    .iter()
    .position(|m| input == *m || input == &m[..3] || (*m == "september" && input == "sept"))
    .map(|i| i as u32 + 1)
}
fn relative(input: &str, ctx: Context) -> Result<Option<Range>> {
    let today = ctx.today;
    let fixed = |a, b| Range::new(Some(a), Some(b)).map(Some);
    if input == "today" {
        return fixed(today, today);
    }
    if input == "yesterday" {
        let d = today
            .pred_opt()
            .ok_or("No date before the reference date")?;
        return fixed(d, d);
    }
    if matches!(input, "all" | "all history") {
        return Ok(Some(Range::default()));
    }
    let days = input.strip_prefix("last ").unwrap_or(input);
    let days = days
        .strip_suffix(" days")
        .or_else(|| days.strip_suffix(" day"))
        .or_else(|| days.strip_suffix('d'));
    if let Some(n) = days.filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())) {
        let n = n
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("Number of days must be positive")?;
        let from = today
            .checked_sub_days(Days::new(n - 1))
            .ok_or("Day range is too large")?;
        return fixed(from, today);
    }
    if matches!(input, "mtd" | "month to date" | "ytd" | "year to date") {
        let m = if matches!(input, "ytd" | "year to date") {
            1
        } else {
            today.month()
        };
        return fixed(ymd(today.year(), m, 1)?, today);
    }
    let Some((which, unit)) = input.split_once(' ') else {
        return Ok(None);
    };
    if !matches!(which, "this" | "last") {
        return Ok(None);
    }
    let last = which == "last";
    let (a, b) = match unit {
        "week" => {
            let offset = (7 + today.weekday().num_days_from_monday()
                - ctx.week_start.num_days_from_monday())
                % 7;
            let a = today
                .checked_sub_days(Days::new(u64::from(offset) + if last { 7 } else { 0 }))
                .ok_or("Week is outside supported calendar bounds")?;
            (
                a,
                a.checked_add_days(Days::new(6))
                    .ok_or("Week is outside supported calendar bounds")?,
            )
        }
        "month" | "quarter" => {
            let count = if unit == "quarter" { 3 } else { 1 };
            let m = if count == 3 {
                (today.month0() / 3) * 3 + 1
            } else {
                today.month()
            };
            let mut a = ymd(today.year(), m, 1)?;
            if last {
                a = a
                    .checked_sub_months(Months::new(count))
                    .ok_or("Period is outside supported calendar bounds")?;
            }
            month_span(a.year(), a.month(), count)?
        }
        "year" => {
            let y = today.year() - i32::from(last);
            (ymd(y, 1, 1)?, ymd(y, 12, 31)?)
        }
        _ => return Ok(None),
    };
    fixed(a, b)
}
fn term(input: &str, ctx: Context) -> Result<Term> {
    if let Some(range) = relative(input, ctx)? {
        return Ok(Term::Fixed(range));
    }
    if input.len() == 10 && input.as_bytes().get(4) == Some(&b'-') {
        let d = date(input)?;
        return Ok(Term::Calendar(
            Unit::Day(d.month(), d.day()),
            Some(d.year()),
        ));
    }
    if input.len() == 7 && input.as_bytes().get(4) == Some(&b'-') {
        let y = year(&input[..4])?;
        if !input[5..].bytes().all(|b| b.is_ascii_digit()) {
            return Err("Invalid month; use YYYY-MM".into());
        }
        let m = input[5..]
            .parse::<u32>()
            .ok()
            .filter(|m| (1..=12).contains(m))
            .ok_or("Invalid month; use YYYY-MM")?;
        return Ok(Term::Calendar(Unit::Month(m), Some(y)));
    }
    let words = input.split_whitespace().collect::<Vec<_>>();
    if let [a] = words.as_slice()
        && a.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(Term::Calendar(Unit::Year, Some(year(a)?)));
    }
    let Some(first) = words.first() else {
        return Err("Enter a period or choose a preset".into());
    };
    if let Some(q) = first
        .strip_prefix('q')
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|q| (1..=4).contains(q))
    {
        return match words.as_slice() {
            [_] => Ok(Term::Calendar(Unit::Quarter(q), None)),
            [_, y] => Ok(Term::Calendar(Unit::Quarter(q), Some(year(y)?))),
            _ => Err("Use Q1–Q4, optionally followed by a four-digit year".into()),
        };
    }
    if let Some(m) = month(first) {
        let (unit, y) = match words.as_slice() {
            [_] => (Unit::Month(m), None),
            [_, y] if y.len() == 4 => (Unit::Month(m), Some(year(y)?)),
            [_, d] => (
                Unit::Day(
                    m,
                    d.parse()
                        .map_err(|_| "Use a day number or four-digit year")?,
                ),
                None,
            ),
            [_, d, y] => (
                Unit::Day(m, d.parse().map_err(|_| "Use a day number")?),
                Some(year(y)?),
            ),
            _ => return Err("Use a month, optional day, and four-digit year".into()),
        };
        return Ok(Term::Calendar(unit, y));
    }
    Err("Use a year, month, ISO date, preset, or range such as Jun ... Nov".into())
}

/// Resolves a period expression to inclusive dates. `last 7 days` includes
/// `ctx.today`, and `> Q2` starts on the first day of the next quarter.
///
/// An omitted year comes from the other endpoint, as in `Jun ... Nov 2025`,
/// or defaults to `ctx.reference_year`. Specify both years to cross a year boundary.
/// Invalid expressions, reversed bounds and years outside `0001`–`9999` return an error.
pub fn resolve(input: &str, ctx: Context) -> Result<Range> {
    if !(1..=9999).contains(&ctx.reference_year) || !(1..=9999).contains(&ctx.today.year()) {
        return Err("Reference year/date must be within 0001–9999".into());
    }
    let input = input.trim().to_ascii_lowercase().replace(',', " ");
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    for op in [">=", "<=", ">", "<"] {
        if let Some(rest) = input.strip_prefix(op) {
            let r = term(rest.trim(), ctx)?.range(ctx.reference_year)?;
            return match op {
                ">=" => Range::new(
                    Some(r.from.ok_or("Comparison requires a bounded period")?),
                    None,
                ),
                "<=" => Range::new(
                    None,
                    Some(r.to.ok_or("Comparison requires a bounded period")?),
                ),
                ">" => Range::new(
                    Some(
                        r.to.and_then(|d| d.succ_opt())
                            .ok_or("No date after this period")?,
                    ),
                    None,
                ),
                _ => Range::new(
                    None,
                    Some(
                        r.from
                            .and_then(|d| d.pred_opt())
                            .ok_or("No date before this period")?,
                    ),
                ),
            };
        }
    }
    let parts = input.split_whitespace().collect::<Vec<_>>();
    let separated = input.split_once("...").or_else(|| input.split_once(" - "));
    let separated = separated.or(match parts.as_slice() {
        [a, b] if a.len() == 10 && b.len() == 10 => Some((*a, *b)),
        _ => None,
    });
    if let Some((left, right)) = separated {
        let a = term(left.trim(), ctx)?;
        let b = term(right.trim(), ctx)?;
        let start_year = a.year().or(b.year()).unwrap_or(ctx.reference_year);
        let end_year = b.year().or(a.year()).unwrap_or(ctx.reference_year);
        let a = a.range(start_year)?;
        let b = b.range(end_year)?;
        return Range::new(
            Some(a.from.ok_or("Range start must be a bounded period")?),
            Some(b.to.ok_or("Range end must be a bounded period")?),
        );
    }
    term(&input, ctx)?.range(ctx.reference_year)
}
