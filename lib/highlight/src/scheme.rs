use std::sync::LazyLock;
use syntect::highlighting::{Color, Theme};
use two_face::theme::{EmbeddedLazyThemeSet, EmbeddedThemeName};

static THEMES: LazyLock<EmbeddedLazyThemeSet> = LazyLock::new(two_face::theme::extra);

/// Brighter than this on average, a background calls for dark text.
const MIDDLE: u32 = 128;

/// A set of colours for the parts of a syntax.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scheme(EmbeddedThemeName);

/// A colour as red, green and blue.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Colour(pub [u8; 3]);

impl From<Color> for Colour {
    fn from(colour: Color) -> Self {
        Self([colour.r, colour.g, colour.b])
    }
}

impl Scheme {
    /// All of them, by name.
    #[must_use]
    pub fn all() -> Vec<Self> {
        let names = EmbeddedLazyThemeSet::theme_names().iter().copied();
        let schemes = names.map(Self).filter(|scheme| scheme.has_colours());
        let mut schemes: Vec<_> = schemes.collect();
        schemes.sort_by_key(|scheme| scheme.name().to_lowercase());
        schemes
    }

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|scheme| scheme.name() == name)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.0.as_name()
    }

    /// Whether its colours are made for a dark background.
    #[must_use]
    pub fn is_dark(self) -> bool {
        let channels = self.background().0.map(u32::from);
        let sum: u32 = channels.iter().sum();
        sum < MIDDLE.saturating_mul(3)
    }

    /// The colour of text that the syntax says nothing about.
    #[must_use]
    pub fn foreground(self) -> Colour {
        let colour = self.theme().settings.foreground;
        colour.map(Colour::from).unwrap_or_default()
    }

    #[must_use]
    pub fn background(self) -> Colour {
        let colour = self.theme().settings.background;
        colour.map(Colour::from).unwrap_or(Colour([u8::MAX; 3]))
    }

    pub(crate) fn theme(self) -> &'static Theme {
        THEMES.get(self.0)
    }

    /// Whether it has colours of its own rather than numbers in the palette of a terminal.
    fn has_colours(self) -> bool {
        let of_terminal = [
            EmbeddedThemeName::Ansi,
            EmbeddedThemeName::Base16,
            EmbeddedThemeName::Base16_256,
        ];
        !of_terminal.contains(&self.0)
    }
}

#[cfg(test)]
mod tests;
