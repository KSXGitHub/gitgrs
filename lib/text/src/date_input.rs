use crate::take::{take_any, take_digits, take_number, take_while};
use derive_more::{Display, Error};
use jiff::{Span, Timestamp, ToSpan, ZonedDateTime, civil::DateTime, fmt::rfc2822, tz};

/// A text that names no date.
#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("this is not a date")]
pub struct InvalidDate;

/// The time that a text means, in seconds since 1970. It can be relative to `now`, such as
/// `2 weeks ago`, and without a timezone it is in that of `now`.
///
/// # Errors
///
/// If the text names no date.
pub fn parse_date(text: &str, now: &ZonedDateTime) -> Result<i64, InvalidDate> {
    let text = text.trim();
    relative(text, now)
        .or_else(|| internal(text))
        .or_else(|| iso(text, now))
        .or_else(|| rfc2822::parse(text).ok())
        .map(|time| time.timestamp())
        .map(Timestamp::as_second)
        .ok_or(InvalidDate)
}

/// `yesterday` or `3 days ago`.
fn relative(text: &str, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    match text.to_ascii_lowercase().as_str() {
        "now" => return Some(now.clone()),
        "today" => return now.start_of_day().ok(),
        "yesterday" => return now.checked_sub(1.day()).ok(),
        _ => {}
    }
    let (count, rest) = take_digits(text, 9)?;
    let (unit, rest) = take_while(rest.trim_start(), |letter| letter.is_ascii_alphabetic())?;
    if !rest.trim_start().eq_ignore_ascii_case("ago") {
        return None;
    }
    now.checked_sub(span(count.parse().ok()?, unit)?).ok()
}

fn span(count: i64, unit: &str) -> Option<Span> {
    let unit = unit.to_ascii_lowercase();
    let span = Span::new();
    let span = match unit.strip_suffix('s').unwrap_or(&unit) {
        "second" => span.try_seconds(count),
        "minute" => span.try_minutes(count),
        "hour" => span.try_hours(count),
        "day" => span.try_days(count),
        "week" => span.try_weeks(count),
        "month" => span.try_months(count),
        "year" => span.try_years(count),
        _ => return None,
    };
    span.ok()
}

/// The form in git's objects: seconds and an offset.
fn internal(text: &str) -> Option<ZonedDateTime> {
    let (seconds, rest) = take_digits(text, 18)?;
    let (_, rest) = take_any(rest, &[' '])?;
    let (offset, rest) = take_offset(rest)?;
    let time = Timestamp::from_second(seconds.parse().ok()?).ok()?;
    rest.is_empty()
        .then(|| time.to_zoned_datetime(offset.to_time_zone()))
}

/// ISO 8601, and what people make of it.
fn iso(text: &str, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    let (date, rest) = take_date(text)?;
    let (time, rest) = match take_any(rest, &['T', 't', ' ']) {
        Some((_, rest)) => take_time(rest)?,
        None => ([0; 3], rest),
    };
    let rest = rest.trim_start();
    if rest.is_empty() {
        return at(date, time, now.time_zone().clone());
    }
    let (offset, rest) = take_offset(rest)?;
    rest.is_empty()
        .then(|| at(date, time, offset.to_time_zone()))?
}

fn at(
    [year, month, day]: [i32; 3],
    [hour, minute, second]: [i32; 3],
    zone: tz::TimeZone,
) -> Option<ZonedDateTime> {
    let small = |number: i32| i8::try_from(number).ok();
    let time = DateTime::new(
        i16::try_from(year).ok()?,
        small(month)?,
        small(day)?,
        small(hour)?,
        small(minute)?,
        small(second)?,
        0,
    );
    time.ok()?.to_zoned_datetime(zone).ok()
}

/// A year, with a month and a day if they are there.
fn take_date(input: &str) -> Option<([i32; 3], &str)> {
    let (year, mut rest) = take_number(input, 4)?;
    let mut date = [year, 1, 1];
    for part in date.iter_mut().skip(1) {
        let Some((number, after)) = take_part(rest, &['-', '.', '/']) else {
            break;
        };
        *part = number;
        rest = after;
    }
    Some((date, rest))
}

/// An hour, with a minute and a second if they are there.
fn take_time(input: &str) -> Option<([i32; 3], &str)> {
    let (hour, mut rest) = take_number(input, 2).or_else(|| take_number(input, 1))?;
    let mut time = [hour, 0, 0];
    for part in time.iter_mut().skip(1) {
        let Some((number, after)) = take_part(rest, &[':']) else {
            break;
        };
        *part = number;
        rest = after;
    }
    Some((time, rest))
}

/// Two digits, or one after a separator.
fn take_part<'text>(input: &'text str, separators: &[char]) -> Option<(i32, &'text str)> {
    match take_any(input, separators) {
        Some((_, rest)) => take_number(rest, 2).or_else(|| take_number(rest, 1)),
        None => take_number(input, 2),
    }
}

/// `Z`, `+07`, `+0700` or `+07:00`.
fn take_offset(input: &str) -> Option<(tz::Offset, &str)> {
    if let Some((_, rest)) = take_any(input, &['Z', 'z']) {
        return Some((tz::Offset::UTC, rest));
    }
    let (sign, rest) = take_any(input, &['+', '-'])?;
    let (hours, rest) = take_number(rest, 2)?;
    let (minutes, rest) = match take_any(rest, &[':']) {
        Some((_, rest)) => take_number(rest, 2)?,
        None => take_number(rest, 2).unwrap_or((0, rest)),
    };
    let seconds = hours
        .saturating_mul(60)
        .saturating_add(minutes)
        .saturating_mul(60);
    let signed = if sign == '-' {
        seconds.saturating_neg()
    } else {
        seconds
    };
    Some((tz::Offset::from_seconds(signed).ok()?, rest))
}

#[cfg(test)]
mod tests;
