use languages::LANGUAGES;
use regex::bytes::Regex;

mod languages;

#[cfg(test)]
mod tests;

/// Which lines of a file head the hunks below them, such as the first line of a function.
#[derive(Clone, Debug, Default)]
pub struct HeadingRule {
    /// Empty for a file of a type that git does not know.
    patterns: Vec<Pattern>,
}

#[derive(Clone, Debug)]
struct Pattern {
    expression: Regex,
    /// Whether a line that fits is no heading, whatever the later patterns say.
    is_exception: bool,
}

impl HeadingRule {
    /// The rule for the files of a language, by the name that the attribute `diff` has for it.
    #[must_use]
    pub fn of_language(name: &str) -> Option<Self> {
        let (_, patterns) = LANGUAGES.iter().find(|(language, _)| *language == name)?;
        Self::parse(patterns)
    }

    /// Read a value of `diff.<driver>.xfuncname`, which has one regular expression in each
    /// line. An exception begins with `!`. `None` if one of them makes no sense.
    #[must_use]
    pub fn parse(patterns: &str) -> Option<Self> {
        let read = |line: &str| {
            let exception = line.strip_prefix('!');
            Some(Pattern {
                expression: Regex::new(exception.unwrap_or(line)).ok()?,
                is_exception: exception.is_some(),
            })
        };
        let patterns = patterns.lines().filter(|line| !line.is_empty());
        let patterns = patterns.map(read).collect::<Option<_>>()?;
        Some(Self { patterns })
    }

    /// The part of a line that is shown if it heads a hunk. A group says which part.
    pub(crate) fn heading<'line>(&self, line: &'line [u8]) -> Option<&'line [u8]> {
        if self.patterns.is_empty() {
            return is_usual_heading(line).then_some(line);
        }
        let mut patterns = self.patterns.iter();
        let (captures, is_exception) = patterns.find_map(|pattern| {
            let captures = pattern.expression.captures(line)?;
            Some((captures, pattern.is_exception))
        })?;
        if is_exception {
            return None;
        }
        let part = captures.get(1).or_else(|| captures.get(0))?;
        Some(part.as_bytes())
    }
}

/// Git's rule for a file of a type it does not know.
fn is_usual_heading(line: &[u8]) -> bool {
    line.first()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
}
