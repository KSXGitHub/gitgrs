use super::{DateFormat, PREDEFINED_DATE_FORMATS};
use pretty_assertions::assert_eq;

fn write(pattern: &str, seconds: i64, offset: i32) -> String {
    let format = DateFormat::try_from(pattern.to_owned()).expect("a valid pattern");
    format.write(seconds, offset)
}

#[test]
fn a_date_is_in_the_timezone_of_its_author() {
    assert_eq!(
        DateFormat::default().write(1_700_000_000, 25_200),
        "2023-11-15T05:13+0700",
    );
    assert_eq!(
        DateFormat::default().write(1_700_000_000, -12_600),
        "2023-11-14T18:43-0330",
    );
    assert_eq!(write("%d/%m/%y", 0, 0), "01/01/70");
}

#[test]
fn every_predefined_format_works() {
    for pattern in PREDEFINED_DATE_FORMATS {
        assert!(
            write(pattern, 1_700_000_000, 0).starts_with("2023"),
            "{pattern}",
        );
    }
}

#[test]
fn an_unknown_field_is_an_error() {
    assert!(DateFormat::try_from("%Y %!".to_owned()).is_err());
}

#[test]
fn a_date_that_no_calendar_has_is_written_as_a_number() {
    assert_eq!(write("%Y", i64::MAX, 0), i64::MAX.to_string());
    assert_eq!(write("%Y", 0, i32::MAX), "1970");
}

#[test]
fn a_date_as_a_whole_is_written_as_by_other_programs() {
    for (pattern, expected) in [
        ("%c", "Wed Nov 15 05:13:20 2023"),
        ("%x", "11/15/23"),
        ("%X", "05:13:20"),
        ("%r", "05:13:20 AM"),
    ] {
        assert_eq!(write(pattern, 1_700_000_000, 25_200), expected, "{pattern}");
    }
}
