use crate::{Hunk, LineRange};
use std::fmt;

impl fmt::Display for Hunk {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (old, new) = (Extent(self.old), Extent(self.new));
        write!(formatter, "@@ -{old} +{new} @@")?;
        if !self.heading.is_empty() {
            write!(formatter, " {}", self.heading)?;
        }
        Ok(())
    }
}

/// A range in the notation of a hunk header.
struct Extent(LineRange);

impl fmt::Display for Extent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(range) = self;
        match range.len() {
            // Nothing is at the line after this one.
            0 => write!(formatter, "{},0", range.start.0),
            1 => write!(formatter, "{}", range.start.number()),
            count => write!(formatter, "{},{count}", range.start.number()),
        }
    }
}
