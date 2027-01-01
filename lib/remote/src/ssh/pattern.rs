/// The patterns of a `Host` line or of a `known_hosts` entry. A name matches if
/// one of them matches and none that starts with `!` does.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct PatternList(Vec<Pattern>);

#[derive(Clone, Debug, Eq, PartialEq)]
struct Pattern {
    excludes: bool,
    text: String,
}

impl PatternList {
    pub(super) fn matches(&self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        let (excluding, including) = self
            .0
            .iter()
            .filter(|pattern| matches_wildcard(&pattern.text, &name))
            .partition::<Vec<_>, _>(|pattern| pattern.excludes);
        excluding.is_empty() && !including.is_empty()
    }
}

impl<'a> FromIterator<&'a str> for PatternList {
    fn from_iter<Patterns: IntoIterator<Item = &'a str>>(patterns: Patterns) -> Self {
        let patterns = patterns.into_iter().map(|pattern| Pattern {
            excludes: pattern.starts_with('!'),
            text: pattern.trim_start_matches('!').to_ascii_lowercase(),
        });
        Self(patterns.collect())
    }
}

/// Whether `pattern` describes all of `text`. A `*` stands for any number of
/// characters, and a `?` for one.
pub(super) fn matches_wildcard(pattern: &str, text: &str) -> bool {
    let (mut pattern, mut text) = (pattern.as_bytes(), text.as_bytes());
    // What follows the last `*`, and the text that it was tried on.
    let mut last_star = None::<(&[u8], &[u8])>;
    loop {
        match (pattern.split_first(), text.split_first()) {
            (None, None) => return true,
            (Some((b'*', after)), _) => {
                last_star = Some((after, text));
                pattern = after;
            }
            (Some((wanted, after)), Some((found, rest)))
                if matches!(wanted, b'?') || wanted == found =>
            {
                (pattern, text) = (after, rest);
            }
            _ => {
                // The `*` has to cover one more character.
                let Some((after, [_, rest @ ..])) = last_star else {
                    return false;
                };
                last_star = Some((after, rest));
                (pattern, text) = (after, rest);
            }
        }
    }
}

#[cfg(test)]
mod tests;
