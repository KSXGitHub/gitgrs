use super::{InvalidDate, parse_date};
use jiff::{
    ZonedDateTime,
    tz::{Offset, TimeZone},
};
use pretty_assertions::assert_eq;

fn now() -> ZonedDateTime {
    let zone = TimeZone::fixed(Offset::constant(7));
    let time = jiff::civil::date(2026, 3, 31).at(12, 30, 15, 0);
    time.to_zoned_datetime(zone).expect("a valid time")
}

/// What the text means, written in the timezone of whoever typed it.
fn read(text: &str) -> String {
    let seconds = parse_date(text, &now()).unwrap_or_else(|_| panic!("{text:?} is a date"));
    let time = jiff::Timestamp::from_second(seconds).expect("a valid time");
    time.to_zoned_datetime(now().time_zone().clone())
        .strftime("%F %T")
        .to_string()
}

#[test]
fn missing_parts_of_a_date_are_the_first() {
    assert_eq!(read("2025"), "2025-01-01 00:00:00");
    for month in ["2025-04", "2025.04", "202504", "2025/4"] {
        assert_eq!(read(month), "2025-04-01 00:00:00", "{month}");
    }
    for day in [
        "2025-04-09",
        "2025.04.09",
        "20250409",
        "2025-04.09",
        " 2025-4-9 ",
    ] {
        assert_eq!(read(day), "2025-04-09 00:00:00", "{day}");
    }
}

#[test]
fn a_time_can_follow() {
    for time in ["T10", " 10", "T10:00", "T1000", " 10:00:00", "T100000"] {
        assert_eq!(
            read(&format!("2025-04-09{time}")),
            "2025-04-09 10:00:00",
            "{time}",
        );
    }
    assert_eq!(read("20250409T101112"), "2025-04-09 10:11:12");
    assert_eq!(read("2025-04-09 8:05"), "2025-04-09 08:05:00");
}

#[test]
fn a_timezone_can_follow_the_time() {
    for zone in ["Z", "+0000", "-0000", "+00", "+00:00", " +0000"] {
        assert_eq!(
            read(&format!("2025-04-09T10:00{zone}")),
            "2025-04-09 17:00:00",
            "{zone}",
        );
    }
    assert_eq!(read("2025-04-09T10:00-0330"), "2025-04-09 20:30:00");
    assert_eq!(read("2025-04-09Z"), "2025-04-09 07:00:00");
}

#[test]
fn dates_of_mail_and_of_git_are_read() {
    assert_eq!(
        read("Wed, 9 Apr 2025 10:00:00 +0000"),
        "2025-04-09 17:00:00",
    );
    assert_eq!(
        read("Wed, 9 Apr 2025 10:00:00 -0500"),
        "2025-04-09 22:00:00",
    );
    assert_eq!(read("0 +0200"), "1970-01-01 07:00:00");
}

#[test]
fn a_date_can_be_relative_to_now() {
    assert_eq!(read("now"), "2026-03-31 12:30:15");
    assert_eq!(read("Today"), "2026-03-31 00:00:00");
    assert_eq!(read("yesterday"), "2026-03-30 12:30:15");
    assert_eq!(read("10 seconds ago"), "2026-03-31 12:30:05");
    assert_eq!(read("1 minute ago"), "2026-03-31 12:29:15");
    assert_eq!(read("2 Hours Ago"), "2026-03-31 10:30:15");
    assert_eq!(read("3 days ago"), "2026-03-28 12:30:15");
    assert_eq!(read("2 weeks ago"), "2026-03-17 12:30:15");
    assert_eq!(read("1 month ago"), "2026-02-28 12:30:15");
    assert_eq!(read("1year ago"), "2025-03-31 12:30:15");
}

#[test]
fn anything_else_is_an_error() {
    let texts = [
        "",
        "soon",
        "25",
        "2025-13",
        "2025-02-30",
        "2025-04-09x",
        "2025-04-09T",
        "2025-04-09 25:00",
        "2025-04-09T10:00+",
        "2025-04-09T10:00Zx",
        "3 apples ago",
        "3 days",
        "999999999 years ago",
        "0 +0200x",
        "1234567890",
    ];
    for text in texts {
        assert_eq!(parse_date(text, &now()), Err(InvalidDate), "{text:?}");
    }
}
