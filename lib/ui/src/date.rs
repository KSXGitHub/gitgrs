use gitgrs_git::Timestamp;
use jiff::{fmt::strtime, tz::Offset};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Say when something happened as somebody who reads it at `now` would, in the time zone of
/// where it happened.
pub(crate) fn describe(date: Timestamp, now: i64) -> String {
    let age = now.saturating_sub(date.seconds);
    if !(0..7 * DAY).contains(&age) {
        return absolute(date, now).unwrap_or_else(|| format!("@{}", date.seconds));
    }
    let in_units = |unit: i64| {
        let rounded = age.saturating_add(unit / 2).checked_div(unit);
        rounded.unwrap_or_default()
    };
    let many = |count: i64, one: &str, unit: &str| match count {
        1 => one.to_owned(),
        _ => format!("{count} {unit} ago"),
    };
    match age {
        0..30 => "Now".to_owned(),
        30..1770 => many(in_units(MINUTE), "A minute ago", "minutes"),
        1770..2700 => "Half an hour ago".to_owned(),
        2700..84600 => many(in_units(HOUR), "An hour ago", "hours"),
        _ => many(in_units(DAY), "A day ago", "days"),
    }
}

/// The date itself, without the year if it is the current one.
fn absolute(date: Timestamp, now: i64) -> Option<String> {
    let offset = Offset::from_seconds(date.offset_seconds).unwrap_or(Offset::UTC);
    let at = |seconds: i64| {
        let time = jiff::Timestamp::from_second(seconds).ok()?;
        Some(time.to_zoned_datetime(offset.to_time_zone()))
    };
    let then = at(date.seconds)?;
    let is_this_year = at(now).is_some_and(|now| now.year() == then.year());
    let format = if is_this_year {
        "%b %-d, %H:%M"
    } else {
        "%b %-d %Y, %H:%M"
    };
    strtime::format(format, &then).ok()
}

#[cfg(test)]
mod tests;
