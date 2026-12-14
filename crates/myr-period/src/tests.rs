use super::*;
fn context() -> Context {
    Context::new(date("2026-09-18").unwrap())
}
#[test]
fn expressions_have_literal_inclusive_bounds() {
    for (input, from, to) in [
        ("Jun", "2026-06-01", "2026-06-30"),
        (" April, 2026 ", "2026-04-01", "2026-04-30"),
        ("aPR 2026", "2026-04-01", "2026-04-30"),
        ("2026-04", "2026-04-01", "2026-04-30"),
        ("2025", "2025-01-01", "2025-12-31"),
        ("Jun - Nov", "2026-06-01", "2026-11-30"),
        ("Jun ... Nov", "2026-06-01", "2026-11-30"),
        ("Jun...Nov", "2026-06-01", "2026-11-30"),
        ("2024 - 2026", "2024-01-01", "2026-12-31"),
        ("Jun - today", "2026-06-01", "2026-09-18"),
        ("Jun - Nov 2025", "2025-06-01", "2025-11-30"),
        ("Jun 2025 - Nov", "2025-06-01", "2025-11-30"),
        ("Nov 2025 - Feb 2026", "2025-11-01", "2026-02-28"),
        ("2026-06-12 ... 2026-07-03", "2026-06-12", "2026-07-03"),
        ("2026-06-12 2026-07-03", "2026-06-12", "2026-07-03"),
        ("Jun - 2025-11-12", "2025-06-01", "2025-11-12"),
        ("Jun 25 - Nov 25", "2026-06-25", "2026-11-25"),
        ("June 25, 2025", "2025-06-25", "2025-06-25"),
        ("7d", "2026-09-12", "2026-09-18"),
        ("7 days", "2026-09-12", "2026-09-18"),
        ("last 7 days", "2026-09-12", "2026-09-18"),
        ("1 day", "2026-09-18", "2026-09-18"),
        ("last 30 days", "2026-08-20", "2026-09-18"),
        ("this week", "2026-09-14", "2026-09-20"),
        ("last week", "2026-09-07", "2026-09-13"),
        ("this month", "2026-09-01", "2026-09-30"),
        ("last month", "2026-08-01", "2026-08-31"),
        ("this quarter", "2026-07-01", "2026-09-30"),
        ("last quarter", "2026-04-01", "2026-06-30"),
        ("this year", "2026-01-01", "2026-12-31"),
        ("last year", "2025-01-01", "2025-12-31"),
        ("month to date", "2026-09-01", "2026-09-18"),
        ("mtd", "2026-09-01", "2026-09-18"),
        ("year to date", "2026-01-01", "2026-09-18"),
        ("ytd", "2026-01-01", "2026-09-18"),
        ("Q2 2026", "2026-04-01", "2026-06-30"),
        ("Q1 - Q3 2025", "2025-01-01", "2025-09-30"),
        ("today", "2026-09-18", "2026-09-18"),
        ("yesterday", "2026-09-17", "2026-09-17"),
        ("Feb 2024", "2024-02-01", "2024-02-29"),
        ("Feb 1900", "1900-02-01", "1900-02-28"),
        ("Feb 2000", "2000-02-01", "2000-02-29"),
        ("0001", "0001-01-01", "0001-12-31"),
        ("Dec 9999", "9999-12-01", "9999-12-31"),
        ("0001-01-01 ... 9999-12-31", "0001-01-01", "9999-12-31"),
    ] {
        let got = resolve(input, context()).unwrap_or_else(|e| panic!("{input}: {e}"));
        assert_eq!(
            got,
            Range::new(Some(date(from).unwrap()), Some(date(to).unwrap())).unwrap(),
            "{input}"
        );
        assert_eq!(resolve(&got.expression(), context()).unwrap(), got);
        let bounds = (from.to_owned(), to.to_owned());
        assert_eq!(got.report_bounds(), bounds, "{input}");
        let restored = Range::from_report_bounds(from, to).unwrap();
        assert_eq!(restored.report_bounds(), bounds, "{input}");
    }
}
#[test]
fn open_ranges_do_not_substitute_today() {
    for (input, from, to, label) in [
        (">= Jun", Some("2026-06-01"), None, "2026-06-01 onward"),
        ("> Jun", Some("2026-07-01"), None, "2026-07-01 onward"),
        ("<= Jun", None, Some("2026-06-30"), "Through 2026-06-30"),
        ("< Jun", None, Some("2026-05-31"), "Through 2026-05-31"),
        ("< today", None, Some("2026-09-17"), "Through 2026-09-17"),
        ("all", None, None, "All history"),
    ] {
        let got = resolve(input, context()).unwrap();
        assert_eq!(got.from, from.map(|s| date(s).unwrap()));
        assert_eq!(got.to, to.map(|s| date(s).unwrap()));
        assert_eq!(got.label(), label);
        assert_eq!(resolve(&got.expression(), context()).unwrap(), got);
        let (from, to) = got.report_bounds();
        assert_eq!(
            Range::from_report_bounds(&from, &to)
                .unwrap()
                .report_bounds(),
            (from, to)
        );
    }
    assert_eq!(
        Range::default().report_bounds(),
        ("0001-01-01".into(), "9999-12-31".into())
    );
    let all = Range::from_report_bounds("0001-01-01", "9999-12-31");
    assert_eq!(all, Ok(Range::default()));
}
#[test]
fn reference_year_week_policy_and_year_boundaries_are_explicit() {
    let mut ctx = context();
    ctx.reference_year = 2024;
    assert_eq!(
        resolve("Feb", ctx).unwrap().to,
        Some(date("2024-02-29").unwrap())
    );
    assert_eq!(resolve("today", ctx).unwrap().from, Some(ctx.today));
    ctx.week_start = Weekday::Sun;
    assert_eq!(
        resolve("this week", ctx).unwrap().report_bounds(),
        ("2026-09-13".into(), "2026-09-19".into())
    );
    ctx.today = date("2024-01-02").unwrap();
    for (input, from, to) in [
        ("last month", "2023-12-01", "2023-12-31"),
        ("last quarter", "2023-10-01", "2023-12-31"),
        ("7d", "2023-12-27", "2024-01-02"),
    ] {
        assert_eq!(
            resolve(input, ctx).unwrap().report_bounds(),
            (from.into(), to.into())
        );
    }
}
#[test]
fn invalid_incomplete_reversed_and_unrecognized_input_is_rejected() {
    for input in [
        "",
        "0000-12-31",
        "10000-01-01",
        "1900-02-29",
        "2026-02-29",
        "2024-13",
        "2024-+1",
        "Feb 30",
        "2026-04-31",
        "Nov - Feb",
        "2026 - 2024",
        "Jun -",
        "Jun...",
        "...Nov",
        "Jun 25 - Jun 24",
        "25",
        "Q5",
        "0d",
        "-7d",
        "2024 nonsense",
        "Juneau",
        "Jun 2025 extra",
        "2026-6-1",
        "Jun-Nov",
        "all - Jun",
        "> all",
        "2026-06-01...2026-05-01",
        "last 999999999999999999999 days",
        "> 9999",
        "< 0001",
        "0000",
        "+001-01-01",
    ] {
        assert!(
            resolve(input, context()).is_err(),
            "unexpected success: {input}"
        );
    }
}
