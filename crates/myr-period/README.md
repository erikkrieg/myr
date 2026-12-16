# myr-period

Pure inclusive calendar ranges shared by CLI reports and the optional TUI picker.
`resolve(text, Context { today, reference_year, week_start })` returns `Range`
with optional start/end dates. It never reads a clock or evaluates financial data.
The host supplies its local calendar date, resolves once and stores concrete bounds.
`Context::new(today)` uses today's year and Monday as the week start.

When the input omits the year, Myr resolves month names like `Jun` and
dates like `Jun 25` using `reference_year`.

| Input | Meaning |
| --- | --- |
| `Jun`, `April, 2026`, `2026-04` | Whole month |
| `2025` | Whole calendar year |
| `June 25, 2025`, `2026-06-12` | One inclusive date |
| `Jun - Nov`, `Jun ... Nov`, `Jun...Nov` | First day of June through the last day of November |
| `Jun - Nov 2025`, `Jun 2025 - Nov` | Both endpoints in 2025 |
| `Nov 2025 - Feb 2026` | Explicit cross-year range |
| `Jun 25 - Nov 25` | June 25 through November 25 |
| `2026-06-12 2026-07-03` | Range between two ISO dates, inclusive |
| `Q2 2026`, `Q1 - Q3 2026` | One or more whole quarters |
| `>= Jun` | June 1 onward |
| `> Jun` | July 1 onward |
| `<= Jun` | Through June 30 |
| `< Jun` | Through May 31 |
| `7d`, `7 days`, `last 7 days` | Seven dates including today |
| `this week`, `this month`, `this quarter`, `this year` | Whole calendar period, including future dates |
| `last week`, `last month`, `last quarter`, `last year` | Previous whole calendar period |
| `mtd`, `month to date`, `ytd`, `year to date` | Period start through today |
| `today`, `yesterday` | One date |
| `all`, `all history` | No lower or upper bound |

Names are case-insensitive; surrounding/repeated whitespace is insignificant.
Hyphenated range separators require surrounding spaces; ellipses do not.
Years have four digits. A year on either endpoint applies to the other, unless
both specify their own years. Inverted ranges (including `Nov - Feb`) are errors;
there is no implicit rollover or future truncation. Unknown text is rejected.
Bounds outside 0001–9999 are unsupported.

`Range::label()` describes concrete bounds; `expression()` round-trips them.
`report_bounds()` and `from_report_bounds()` bridge APIs whose ISO-date columns
use 0001-01-01/9999-12-31 as unbounded sentinels. The bridge canonicalizes those
endpoint dates as unrestricted; it preserves queried dates, not the distinction
between an explicit extreme endpoint and an open bound. Keep optional bounds in new APIs.

Chrono supplies date arithmetic. A bounded grammar is intentional: general
English parsers introduce dialect, two-digit-year and partial-input conventions
that differ from this contract. No additional parser or calendar dependency is needed.
