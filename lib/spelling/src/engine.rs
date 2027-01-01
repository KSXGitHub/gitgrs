//! The only module that knows which library reads the dictionaries.

/// A dictionary in memory.
pub(crate) struct Engine(spellbook::Dictionary);

impl Engine {
    pub(crate) fn new(rules: &str, words: &str) -> Result<Self, String> {
        spellbook::Dictionary::new(rules, words)
            .map(Self)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn knows(&self, word: &str) -> bool {
        self.0.check(word)
    }

    /// The best come first.
    pub(crate) fn suggest(&self, word: &str) -> Vec<String> {
        let mut suggestions = Vec::new();
        self.0.suggest(word, &mut suggestions);
        suggestions
    }
}
