use crate::xsettings::XSettings;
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

    fn from_dots_per_inch(dots: f32) -> Option<Self> {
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

/// Find the scale that the desktop asks for. `resource` is the value of `Xft.dpi`
/// in the X resources.
pub(crate) fn scale_of_desktop(settings: &XSettings, resource: Option<&str>) -> Scale {
    let integer = |name| settings.integer(name).map(|number| number as f32);
    integer("Xft/DPI")
        .and_then(|dots| Scale::from_dots_per_inch(dots / 1024.0))
        .or_else(|| {
            resource
                .map(str::trim)
                .map(str::parse)
                .and_then(Result::ok)
                .and_then(Scale::from_dots_per_inch)
        })
        .or_else(|| integer("Gdk/WindowScalingFactor").and_then(Scale::new))
        .unwrap_or(Scale::ONE)
}
