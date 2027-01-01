use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The words that the user has added to the dictionary.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PersonalWords {
    #[serde(default)]
    words: BTreeSet<String>,
}

impl PersonalWords {
    pub fn add(&mut self, word: &str) {
        self.words.insert(straight(word));
    }

    /// Whether the word was added, maybe without the capital that starts a sentence or the
    /// `'s` at the end.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        if self.words.is_empty() {
            return false;
        }
        let word = straight(word);
        let stem = word.strip_suffix("'s").unwrap_or(&word);
        let has =
            |word: &str| self.words.contains(word) || self.words.contains(&word.to_lowercase());
        has(&word) || has(stem)
    }
}

fn straight(word: &str) -> String {
    word.replace('’', "'")
}

#[cfg(test)]
mod tests;
