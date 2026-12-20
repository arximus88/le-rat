# datetime

Calendar dates, UTC offsets, time zones, RFC 3339 and HTTP dates in plain Rust, for cookies, logs and anything that shows a time to a person. Tracking: [#241](https://github.com/openrattleorg/rattle/issues/241).

| Module | What | Notes |
|---|---|---|
| `calendar` | `Date`, `Weekday`, `is_leap`, `days_in_month`, `days_from_civil`, `civil_from_days` | The proleptic Gregorian calendar; `Date::new` refuses days that do not exist; `nth_weekday` finds "the second Sunday of March" (5 means the last) |
| `zone` | `Offset`, `Zone`, `Local`, `ZoneError` | `Zone::tzif` reads a compiled zone file (version 1 to 4); `Zone::posix` reads a rule such as `EST5EDT,M3.2.0,M11.1.0`; `Zone::fixed` is one offset |
| `http` | `format`, `parse` | HTTP dates (RFC 9110 section 5.6.7), all three formats read, one written. Moved here from `files`, which re-exports it |
| (root) | `DateTime` | An instant with its offset: `from_unix`, `in_zone`, `new`, `unix`, `date`, `time`, `rfc3339`, `parse_rfc3339` |

## Time zones

The zone database is not bundled. Read the system's copy, for example `/usr/share/zoneinfo/Europe/Paris`, and pass its bytes to `Zone::tzif`. A zone file lists its changes up to some year; after the last one the rule in its footer gives the offset, so a file stays right for years after it was written. Before the first change the first local time type applies, as `zic` intends.

A rule may put daylight time across the new year (the southern hemisphere), give names in angle brackets (`<+0330>-3:30`), and leave out the daylight offset (one hour ahead) or the change time (02:00).

## RFC 3339

`parse_rfc3339` takes only the strict form: `T` (or `t`) between date and time, `Z` or `±hh:mm`, and at most nanoseconds (more digits are cut, not rounded). A leap second (`:60`) and `+24:00` are refused; `-00:00` reads as UTC. `rfc3339` writes the fraction without trailing zeros.

## What it does not do

- **Leap seconds.** A zone file that lists them is refused, as with Unix time.
- **Years before 0000 or after 9999** in `DateTime`: RFC 3339 has four digits for the year. `Date` itself has no limit.
- **Formatting patterns** and month names in other languages.
- **Julian-day rules** (`Jn` and `n` in a POSIX rule): `zic` writes `Mm.w.d` for every zone in the database.

## Tests

`stack/test.sh datetime`. They check every day from 0000-01-01 to 9999-12-31 against a count and the weekday, RFC 3339 against fixed instants, malformed text, and a round trip across the calendar and offsets, a hand-built zone file to the second around each change and under its rule, northern and southern rules, half-hour and quoted offsets, the system's New York file when there is one, and that zone files that are wrong anywhere (magic, length, indices, order, offsets, leap seconds, footer) are refused.
