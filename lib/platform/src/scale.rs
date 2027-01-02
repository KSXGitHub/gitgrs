use derive_more::{Display, Error};
use std::str::FromStr;

#[cfg(test)]
mod tests;

/// How many pixels a point takes.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Scale(f32);

impl Scale {
    pub const ONE: Self = Self(1.0);

    /// A factor outside 0.5 to 8 is brought into that range. `None` if it is no
    /// positive number.
    #[must_use]
    pub fn new(factor: f32) -> Option<Self> {
        (factor.is_finite() && factor > 0.0).then(|| Self(factor.clamp(0.5, 8.0)))
    }

    #[must_use]
    pub fn factor(self) -> f32 {
        self.0
    }

    pub(crate) fn from_dots_per_inch(dots: f32) -> Option<Self> {
        Self::new(dots / 96.0)
    }
}

/// The text is not a positive number.
#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("the scale has to be a positive number")]
pub struct InvalidScale;

impl FromStr for Scale {
    type Err = InvalidScale;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.trim()
            .parse()
            .ok()
            .and_then(Self::new)
            .ok_or(InvalidScale)
    }
}
