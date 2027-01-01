use crate::{Installed, Language, engine::Engine};
use derive_more::{Display, Error};
use encoding_rs::{Encoding, WINDOWS_1252};
use std::{
    borrow::Cow,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

/// The largest dictionaries have about 10 MB.
const MOST_BYTES: u64 = 64 << 20;
/// A longer run of letters is no word, and would take long to look up.
const LONGEST_WORD: usize = 100;

/// The words of a language.
pub struct Dictionary {
    pub language: Language,
    engine: Engine,
}

#[derive(Debug, Display, Error)]
pub enum UnusableDictionary {
    #[display("{}: {source}", path.display())]
    File { path: PathBuf, source: io::Error },
    #[display("{} is too large for a dictionary", _0.display())]
    #[error(ignore)]
    TooLarge(PathBuf),
    #[display("{} is in the encoding {encoding}, which is not supported", path.display())]
    Encoding { path: PathBuf, encoding: String },
    #[display("the dictionary {language} is broken: {reason}")]
    Broken { language: Language, reason: String },
}

impl Dictionary {
    /// # Errors
    ///
    /// If a file cannot be read or understood.
    pub fn load(installed: &Installed) -> Result<Self, UnusableDictionary> {
        let Installed {
            language,
            rules,
            words,
        } = installed;
        let encoded = read(rules)?;
        let encoding = encoding_of(rules, &encoded)?;
        let engine = Engine::new(
            &decode(&encoded, encoding),
            &decode(&read(words)?, encoding),
        );
        let engine = engine.map_err(|reason| UnusableDictionary::Broken {
            language: language.clone(),
            reason,
        })?;
        Ok(Self {
            language: language.clone(),
            engine,
        })
    }

    /// Whether a word is spelled as the dictionary has it.
    #[must_use]
    pub fn knows(&self, word: &str) -> bool {
        let word = plain(word);
        word.len() > LONGEST_WORD || self.engine.knows(&word)
    }

    /// Up to `most` words that may be meant, the best first.
    #[must_use]
    pub fn suggest(&self, word: &str, most: usize) -> Vec<String> {
        let word = plain(word);
        if word.len() > LONGEST_WORD {
            return Vec::new();
        }
        let mut suggestions = self.engine.suggest(&word);
        suggestions.truncate(most);
        suggestions
    }
}

/// The word in the form that dictionaries have: composed letters and a straight apostrophe.
fn plain(word: &str) -> String {
    word.nfc()
        .map(|letter| if letter == '’' { '\'' } else { letter })
        .collect()
}

fn read(path: &Path) -> Result<Vec<u8>, UnusableDictionary> {
    let failure = |source| UnusableDictionary::File {
        path: path.to_owned(),
        source,
    };
    let file = File::open(path).map_err(failure)?;
    let mut content = Vec::new();
    let length = file
        .take(MOST_BYTES.saturating_add(1))
        .read_to_end(&mut content)
        .map_err(failure)?;
    if length as u64 > MOST_BYTES {
        return Err(UnusableDictionary::TooLarge(path.to_owned()));
    }
    Ok(content)
}

/// What the rules say that both files are written in. Without a word about it, that is
/// Latin-1.
fn encoding_of(path: &Path, rules: &[u8]) -> Result<&'static Encoding, UnusableDictionary> {
    let mut lines = rules.split(|byte| *byte == b'\n');
    let Some(name) = lines.find_map(|line| {
        let mut words = std::str::from_utf8(line)
            .ok()?
            .trim_start_matches('\u{feff}')
            .split_whitespace();
        (words.next()? == "SET").then(|| words.next()).flatten()
    }) else {
        return Ok(WINDOWS_1252);
    };
    let label = name.to_ascii_lowercase();
    let label = label.trim_start_matches("microsoft-");
    let label = if label.starts_with("tis620") {
        "tis-620"
    } else {
        label
    };
    Encoding::for_label(label.as_bytes()).ok_or_else(|| UnusableDictionary::Encoding {
        path: path.to_owned(),
        encoding: name.to_owned(),
    })
}

fn decode<'bytes>(bytes: &'bytes [u8], encoding: &'static Encoding) -> Cow<'bytes, str> {
    encoding.decode(bytes).0
}

#[cfg(test)]
mod tests;
