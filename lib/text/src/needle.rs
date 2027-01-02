use memchr::memchr2_iter;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// How many bytes are looked at first for where a match is.
const FIRST_LOOK: usize = 256;

/// A text to look for, whatever its case and however its accents are encoded. One that is
/// typed without accents finds the letters that have them as well.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Needle {
    folded: String,
    accents: Accents,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Accents {
    Compare,
    Ignore,
}

impl Needle {
    /// `None` if there is nothing to look for.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let folded = fold(text, Accents::Compare);
        let has_accents = folded
            .chars()
            .any(|letter| is_combining_mark(letter) || letter == 'đ');
        let accents = if has_accents {
            Accents::Compare
        } else {
            Accents::Ignore
        };
        (!folded.is_empty()).then_some(Self { folded, accents })
    }

    #[must_use]
    pub fn is_in(&self, text: &str) -> bool {
        if text.is_ascii() {
            self.is_in_ascii(text.as_bytes())
        } else {
            fold(text, self.accents).contains(&self.folded)
        }
    }

    /// Where the first match in a text ends.
    #[must_use]
    pub fn end_in(&self, text: &str) -> Option<usize> {
        let starts_with_it = |end: usize| self.is_in(text.get(..end).unwrap_or_default());
        let mut without = 0;
        let mut with = text.floor_char_boundary(FIRST_LOOK);
        while !starts_with_it(with) {
            if with == text.len() {
                return None;
            }
            without = with;
            with = text.ceil_char_boundary(with.saturating_mul(2));
        }
        loop {
            let next = text.ceil_char_boundary(without.saturating_add(1));
            if next >= with {
                return Some(with);
            }
            let middle = text.floor_char_boundary(without.midpoint(with)).max(next);
            if starts_with_it(middle) {
                with = middle;
            } else {
                without = middle;
            }
        }
    }

    fn is_in_ascii(&self, text: &[u8]) -> bool {
        let needle = self.folded.as_bytes();
        let Some(first) = needle.first() else {
            return true;
        };
        memchr2_iter(*first, first.to_ascii_uppercase(), text).any(|start| {
            text.get(start..)
                .and_then(|rest| rest.get(..needle.len()))
                .is_some_and(|found| found.eq_ignore_ascii_case(needle))
        })
    }
}

fn fold(text: &str, accents: Accents) -> String {
    let folded = caseless::default_case_fold_str(text);
    match accents {
        Accents::Compare => folded.nfkd().collect(),
        Accents::Ignore => folded
            .nfkd()
            .filter(|letter| !is_combining_mark(*letter))
            // A letter of its own in Unicode, but typed without the stroke like the others.
            .map(|letter| if letter == 'đ' { 'd' } else { letter })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
