use derive_more::{AsRef, Display};

/// The name of a dictionary, such as `en_US`.
#[derive(AsRef, Clone, Debug, Display, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[as_ref(str)]
pub struct Language(String);

impl Language {
    /// Without a dictionary for the language of the desktop, this is the one to use.
    pub(crate) fn fallback() -> Self {
        Self("en_US".to_owned())
    }

    /// The name that the files of a dictionary have before the dot.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let is_part =
            |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '-' | '.');
        let is_name = !name.is_empty() && !name.starts_with('.') && name.chars().all(is_part);
        is_name.then(|| Self(name.to_owned()))
    }

    /// The language of a locale, which looks like `en_US.UTF-8@modifier`. The one that stands
    /// for no language has none.
    pub(crate) fn of_locale(locale: &str) -> Option<Self> {
        let name = locale.split(['.', '@']).next()?;
        Self::named(name).filter(|language| !matches!(language.0.as_str(), "C" | "POSIX"))
    }

    /// Whether both are the same language, whatever the country.
    pub(crate) fn is_akin_to(&self, other: &Self) -> bool {
        self.stem() == other.stem()
    }

    /// Whether both are the same, however their parts are joined.
    pub(crate) fn is_same_as(&self, other: &Self) -> bool {
        let parts = |language: &Self| language.0.to_ascii_lowercase().replace('-', "_");
        parts(self) == parts(other)
    }

    fn stem(&self) -> String {
        let stem = self.0.split(['_', '-']).next().unwrap_or_default();
        stem.to_ascii_lowercase()
    }
}

#[cfg(test)]
mod tests;
