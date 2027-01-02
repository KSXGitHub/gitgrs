use derive_more::{Display, Error};
use jiff::{Timestamp, fmt::strtime, tz};

/// The formats that the preferences offer.
pub const PREDEFINED_DATE_FORMATS: &[&str] = &[
    "%Y-%m-%dT%R%z",
    "%Y-%m-%d %H:%M:%S",
    "%Y-%m-%d %H:%M",
    "%Y-%m-%d",
    "%Y-%d-%m %H:%M:%S",
    "%Y-%d-%m %H:%M",
    "%Y-%d-%m",
    "%Y-%m %H:%M:%S",
    "%Y-%m %H:%M",
    "%Y-%m",
    "%Y %H:%M:%S",
    "%Y %H:%M",
    "%Y",
];

/// How to write a date, in the notation of `strftime`.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
pub struct DateFormat(String);

/// A pattern with a field that does not exist.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
pub struct InvalidDateFormat(#[error(not(source))] String);

impl Default for DateFormat {
    /// ISO 8601 to the minute.
    fn default() -> Self {
        Self("%Y-%m-%dT%R%z".to_owned())
    }
}

impl TryFrom<String> for DateFormat {
    type Error = InvalidDateFormat;

    fn try_from(pattern: String) -> Result<Self, InvalidDateFormat> {
        write(&pattern, 0, 0).map_err(InvalidDateFormat)?;
        Ok(Self(pattern))
    }
}

impl DateFormat {
    /// Write a time in the timezone of whoever recorded it.
    #[must_use]
    pub fn write(&self, unix_seconds: i64, offset_seconds: i32) -> String {
        // The pattern is known to work, so that only a date out of range fails.
        write(&self.0, unix_seconds, offset_seconds).unwrap_or_else(|_| unix_seconds.to_string())
    }
}

fn write(pattern: &str, unix_seconds: i64, offset_seconds: i32) -> Result<String, String> {
    let describe = |error: jiff::Error| error.to_string();
    let offset = tz::Offset::from_seconds(offset_seconds).unwrap_or(tz::Offset::UTC);
    let time = Timestamp::from_second(unix_seconds).map_err(describe)?;
    let time = time.to_zoned_datetime(offset.to_time_zone());
    // `%c` and `%x` are what `date` prints for them where no language is set.
    let config = strtime::Config::new().custom(strtime::PosixCustom::new());
    let time = strtime::BrokenDownTime::from(&time);
    time.to_string_with_config(&config, pattern)
        .map_err(describe)
}

#[cfg(test)]
mod tests;
