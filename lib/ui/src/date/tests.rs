use super::{DAY, HOUR, MINUTE, describe};
use gitgrs_git::Timestamp;
use pretty_assertions::assert_eq;

/// 2026-12-24 00:16 in Vietnam.
const THEN: i64 = 1_798_046_160;

fn after(age: i64) -> String {
    let date = Timestamp {
        seconds: THEN,
        offset_seconds: 7 * 3600,
    };
    describe(date, THEN + age)
}

#[test]
fn a_recent_date_is_an_age() {
    let cases = [
        (0, "Now"),
        (29, "Now"),
        (30, "A minute ago"),
        (89, "A minute ago"),
        (90, "2 minutes ago"),
        (30 * MINUTE, "30 minutes ago"),
        (59 * MINUTE, "59 minutes ago"),
        (60 * MINUTE - 30, "An hour ago"),
        (90 * MINUTE, "2 hours ago"),
        (23 * HOUR, "23 hours ago"),
        (24 * HOUR, "A day ago"),
        (36 * HOUR, "2 days ago"),
        (6 * DAY, "6 days ago"),
    ];
    for (age, expected) in cases {
        assert_eq!(after(age), expected, "{age}");
    }
}

#[test]
fn another_date_is_written_out_in_its_own_time_zone() {
    assert_eq!(after(7 * DAY), "Dec 24, 00:16");
    assert_eq!(after(-1), "Dec 24, 00:16");
    assert_eq!(after(9 * DAY), "Dec 24 2026, 00:16");
}

#[test]
fn a_date_out_of_range_is_still_a_number() {
    let date = Timestamp {
        seconds: i64::MAX,
        offset_seconds: i32::MAX,
    };
    assert_eq!(describe(date, 0), format!("@{}", i64::MAX));
}
