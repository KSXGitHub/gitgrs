use derive_more::{Display, Into};
use serde::{Deserialize, Serialize};

/// A number that is never outside its bounds, even when a file says so.
#[derive(Clone, Copy, Debug, Deserialize, Display, Eq, Into, PartialEq, Serialize)]
#[serde(from = "u32", into = "u32")]
pub struct Bounded<const MIN: u32, const MAX: u32>(u32);

impl<const MIN: u32, const MAX: u32> Bounded<MIN, MAX> {
    pub const MIN: u32 = MIN;
    pub const MAX: u32 = MAX;

    #[must_use]
    pub const fn new(number: u32) -> Self {
        if number < MIN {
            Self(MIN)
        } else if number > MAX {
            Self(MAX)
        } else {
            Self(number)
        }
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl<const MIN: u32, const MAX: u32> From<u32> for Bounded<MIN, MAX> {
    fn from(number: u32) -> Self {
        Self::new(number)
    }
}

#[cfg(test)]
mod tests;
