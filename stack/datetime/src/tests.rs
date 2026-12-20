//! Dates, zones and RFC 3339 text against instants worked out by hand.

use crate::calendar::{is_leap, Date, Weekday};
use crate::zone::{Offset, Zone, ZoneError};
use crate::DateTime;

fn east(seconds: i32) -> Offset {
    Offset::east(seconds).unwrap()
}

#[test]
fn the_calendar_counts_every_day_from_year_0_to_9999() {
    // Every day, from a count that knows only the length of the months.
    let (mut year, mut month, mut day) = (0i64, 1u32, 1u32);
    let mut weekday = 6; // 0000-01-01 was a Saturday
    for days in -719_528..=2_932_896i64 {
        let date = Date::new(year, month, day).unwrap();
        assert_eq!(Date::from_days(days), date, "day {days}");
        assert_eq!((date.days(), date.weekday().from_sunday()), (days, weekday), "{date:?}");
        let length = match month {
            2 if is_leap(year) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        assert_eq!(Date::new(year, month, length + 1), None);
        weekday = (weekday + 1) % 7;
        if day < length {
            day += 1;
        } else if month < 12 {
            (month, day) = (month + 1, 1);
        } else {
            (year, month, day) = (year + 1, 1, 1);
        }
    }
    assert_eq!((year, month, day), (10_000, 1, 1));
    assert!(is_leap(2000) && is_leap(2024) && !is_leap(1900) && !is_leap(2100) && !is_leap(2023));
    assert_eq!((Date::new(2024, 0, 1), Date::new(2024, 13, 1), Date::new(2024, 1, 0)), (None, None, None));
    assert_eq!(Date::new(2024, 2, 28).unwrap().add_days(1), Date::new(2024, 2, 29).unwrap());
    assert_eq!(Date::new(2024, 3, 1).unwrap().add_days(-1), Date::new(2024, 2, 29).unwrap());
    // The second Sunday of March 2024, the first of November, the last of October.
    let nth = |y, m, w| Date::nth_weekday(y, m, w, Weekday::Sunday).unwrap();
    assert_eq!(nth(2024, 3, 2), Date::new(2024, 3, 10).unwrap());
    assert_eq!(nth(2024, 11, 1), Date::new(2024, 11, 3).unwrap());
    assert_eq!(nth(2024, 10, 5), Date::new(2024, 10, 27).unwrap());
    assert_eq!(nth(2024, 9, 5), Date::new(2024, 9, 29).unwrap());
    assert_eq!(Date::nth_weekday(2024, 3, 0, Weekday::Sunday), None);
}

#[test]
fn rfc3339_text_is_written_and_read_strictly() {
    let at = |t, nanos, offset| DateTime::from_unix(t, nanos, east(offset)).unwrap();
    assert_eq!(at(784_111_777, 0, 0).rfc3339(), "1994-11-06T08:49:37Z");
    assert_eq!(at(784_111_777, 500_000_000, -5 * 3600).rfc3339(), "1994-11-06T03:49:37.5-05:00");
    assert_eq!(at(951_782_399, 123_456_789, 0).rfc3339(), "2000-02-28T23:59:59.123456789Z");
    assert_eq!(at(1_720_094_400, 0, 5 * 3600 + 1800).rfc3339(), "2024-07-04T17:30:00+05:30");
    assert_eq!(at(-1, 0, 0).rfc3339(), "1969-12-31T23:59:59Z");
    assert_eq!(at(-62_167_219_200, 0, 0).rfc3339(), "0000-01-01T00:00:00Z");
    assert_eq!(at(253_402_300_799, 0, 0).rfc3339(), "9999-12-31T23:59:59Z");
    assert_eq!(DateTime::from_unix(253_402_300_800, 0, Offset::UTC), None);
    assert_eq!(DateTime::from_unix(253_402_300_799, 0, east(1)), None);
    assert_eq!(DateTime::from_unix(0, 1_000_000_000, Offset::UTC), None);
    let time = at(784_111_777, 0, -5 * 3600);
    assert_eq!((time.unix(), time.time(), time.date()), (784_111_777, (3, 49, 37), Date::new(1994, 11, 6).unwrap()));

    let read = |text: &str| DateTime::parse_rfc3339(text).map(|t| (t.unix(), t.nanos(), t.offset().seconds()));
    assert_eq!(read("1994-11-06T08:49:37Z"), Some((784_111_777, 0, 0)));
    assert_eq!(read("1994-11-06t03:49:37.5-05:00"), Some((784_111_777, 500_000_000, -18_000)));
    assert_eq!(read("1994-11-06T08:49:37.1234567891z"), Some((784_111_777, 123_456_789, 0)));
    assert_eq!(read("1994-11-06T08:49:37-00:00"), Some((784_111_777, 0, 0)));
    assert_eq!(read("2024-02-29T00:00:00+14:00"), Some((1_709_164_800 - 14 * 3600, 0, 50_400)));
    for text in [
        "", "1994-11-06", "1994-11-06T08:49:37", "1994-11-06 08:49:37Z", "1994-11-06T08:49:60Z", "1994-11-06T24:00:00Z",
        "1994-11-31T08:49:37Z", "2023-02-29T00:00:00Z", "1994-1-06T08:49:37Z", "1994-11-06T08:49:37.Z", "1994-11-06T08:49:37+5:00",
        "1994-11-06T08:49:37+24:00", "1994-11-06T08:49:37+05:60", "1994-11-06T08:49:37+0500", "1994-11-06T08:49:37ZZ",
        "+994-11-06T08:49:37Z", "1994-11-06T08:49:37 Z",
    ] {
        assert_eq!(read(text), None, "{text:?}");
    }
    // What is written is read back, across the calendar and the offsets.
    for t in (-62_167_132_800i64..253_402_200_000).step_by(98_765_431) {
        for (nanos, offset) in [(0, 0), (1, -3600), (999_999_999, 45 * 60), (250_000_000, -(9 * 3600 + 30 * 60))] {
            let time = at(t, nanos, offset);
            assert_eq!(DateTime::parse_rfc3339(&time.rfc3339()), Some(time), "{t}");
        }
    }
}

/// A TZif file: a version 1 part with the same data, then the 64-bit part
/// and the footer, as `zic` writes them.
fn tzif(changes: &[(i64, u8)], types: &[(i32, u8, u8)], chars: &[u8], leaps: u32, footer: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for width in [4, 8] {
        out.extend(b"TZif2");
        out.extend([0; 15]);
        for count in [0, 0, leaps, changes.len() as u32, types.len() as u32, chars.len() as u32] {
            out.extend(count.to_be_bytes());
        }
        for &(at, _) in changes {
            match width {
                4 => out.extend((at.clamp(i32::MIN.into(), i32::MAX.into()) as i32).to_be_bytes()),
                _ => out.extend(at.to_be_bytes()),
            }
        }
        out.extend(changes.iter().map(|&(_, index)| index));
        for &(offset, dst, name) in types {
            out.extend(offset.to_be_bytes());
            out.extend([dst, name]);
        }
        out.extend(chars);
        out.extend(std::iter::repeat_n(0, leaps as usize * (width + 4)));
    }
    out.extend(format!("\n{footer}\n").bytes());
    out
}

const YORK_TYPES: [(i32, u8, u8); 3] = [(-17_762, 0, 0), (-14_400, 1, 4), (-18_000, 0, 8)];
const YORK_CHARS: &[u8] = b"LMT\0EDT\0EST\0";

fn york() -> Vec<u8> {
    tzif(&[(-2_717_650_800, 2), (1_710_054_000, 1), (1_730_613_600, 2)], &YORK_TYPES, YORK_CHARS, 0, "EST5EDT,M3.2.0,M11.1.0")
}

#[test]
fn a_zone_file_and_its_rule_give_the_offset_at_each_instant() {
    let zone = Zone::tzif(&york()).unwrap();
    let local = |t| {
        let local = zone.at(t);
        (local.offset.seconds(), local.dst, local.abbreviation)
    };
    // Before the first change: the first type, local mean time.
    assert_eq!(local(-2_717_650_801), (-17_762, false, "LMT".into()));
    assert_eq!(local(-2_717_650_800), (-18_000, false, "EST".into()));
    // The listed changes of 2024, to the second.
    assert_eq!(local(1_710_053_999), (-18_000, false, "EST".into()));
    assert_eq!(local(1_710_054_000), (-14_400, true, "EDT".into()));
    assert_eq!(local(1_730_613_599), (-14_400, true, "EDT".into()));
    // From the last change on, the footer's rule: 2025's changes are not listed.
    assert_eq!(local(1_730_613_600), (-18_000, false, "EST".into()));
    assert_eq!(local(1_741_503_599).0, -18_000);
    assert_eq!(local(1_741_503_600), (-14_400, true, "EDT".into()));
    assert_eq!(local(1_762_063_199).0, -14_400);
    assert_eq!(local(1_762_063_200).0, -18_000);
    let summer = DateTime::in_zone(1_720_094_400, 0, &zone).unwrap();
    assert_eq!(summer.rfc3339(), "2024-07-04T08:00:00-04:00");
    assert_eq!(summer.unix(), 1_720_094_400);

    // South of the equator, daylight time spans the new year.
    let sydney = Zone::posix("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
    for (t, offset) in [(1_743_868_799, 39_600), (1_743_868_800, 36_000), (1_759_593_599, 36_000), (1_759_593_600, 39_600), (1_735_689_600, 39_600)] {
        assert_eq!(sydney.offset(t).seconds(), offset, "{t}");
    }
    // A zone with no daylight time, a quoted name, and a fixed zone.
    let india = Zone::posix("IST-5:30").unwrap();
    assert_eq!((india.offset(0).seconds(), india.at(0).abbreviation), (19_800, "IST".into()));
    assert_eq!(Zone::posix("<+0330>-3:30").unwrap().offset(0).seconds(), 12_600);
    assert_eq!(Zone::fixed("UTC", Offset::UTC).offset(1_720_094_400), Offset::UTC);

    // The system's own file, where there is one, agrees.
    if let Ok(bytes) = std::fs::read("/usr/share/zoneinfo/America/New_York") {
        let system = Zone::tzif(&bytes).unwrap();
        for t in [-2_717_650_801, 0, 1_710_053_999, 1_710_054_000, 1_720_094_400, 1_741_503_600, 1_762_063_200, 4_102_444_800 + 180 * 86_400] {
            assert_eq!(system.offset(t), zone.offset(t), "{t}");
        }
    }
}

#[test]
fn a_zone_file_that_is_wrong_anywhere_is_refused() {
    let good = york();
    for cut in [0, 3, 20, 44, 60, good.len() - 30, good.len() - 1] {
        assert!(Zone::tzif(&good[..cut]).is_err(), "cut at {cut}");
    }
    let mut magic = good.clone();
    magic[0] = b'X';
    assert_eq!(Zone::tzif(&magic), Err(ZoneError::NotTzif));
    let bad_index = tzif(&[(0, 3)], &YORK_TYPES, YORK_CHARS, 0, "EST5");
    assert_eq!(Zone::tzif(&bad_index), Err(ZoneError::Malformed));
    let unordered = tzif(&[(10, 1), (10, 2)], &YORK_TYPES, YORK_CHARS, 0, "EST5");
    assert_eq!(Zone::tzif(&unordered), Err(ZoneError::Malformed));
    let bad_name = tzif(&[], &[(0, 0, 12)], YORK_CHARS, 0, "");
    assert_eq!(Zone::tzif(&bad_name), Err(ZoneError::Malformed));
    let day_long = tzif(&[], &[(86_400, 0, 0)], YORK_CHARS, 0, "");
    assert_eq!(Zone::tzif(&day_long), Err(ZoneError::Malformed));
    let leaps = tzif(&[], &YORK_TYPES, YORK_CHARS, 1, "EST5");
    assert_eq!(Zone::tzif(&leaps), Err(ZoneError::LeapSeconds));
    let rule = tzif(&[], &YORK_TYPES, YORK_CHARS, 0, "EST5EDT,M3.2.0");
    assert_eq!(Zone::tzif(&rule), Err(ZoneError::BadRule));
    for text in ["", "E5", "EST", "EST5EDT,M13.2.0,M11.1.0", "EST5EDT,M3.0.0,M11.1.0", "EST5EDT,M3.2.7,M11.1.0", "EST5EDT,J60,M11.1.0", "EST5x"] {
        assert_eq!(Zone::posix(text), Err(ZoneError::BadRule), "{text:?}");
    }
    // An empty footer leaves the last listed type in force.
    let fixed = tzif(&[(0, 1)], &YORK_TYPES, YORK_CHARS, 0, "");
    assert_eq!(Zone::tzif(&fixed).unwrap().offset(4_000_000_000).seconds(), -14_400);
}
