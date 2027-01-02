use unicode_normalization::UnicodeNormalization;

/// A longer line is not looked at, because that happens in every frame.
const LONGEST: usize = 16 * 1024;
/// How many different characters are named at most.
const MOST_NAMES: usize = 4;

/// What a line looks like, one character after another.
fn look(line: &str) -> impl Iterator<Item = char> + '_ {
    let drawn = line.trim_end().chars().filter(|character| {
        // They join letters, keep them apart, or choose between the shapes of one.
        !matches!(character, '\u{200C}' | '\u{200D}' | '\u{FE00}'..='\u{FE0F}')
    });
    drawn.nfc().map(|character| match character {
        '\u{A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' => ' ',
        _ => character,
    })
}

/// What `line` has in the place where `other` differs from it, if both look the same. Nothing
/// as well if the other one only has more.
#[must_use]
pub fn hidden_difference(line: &str, other: &str) -> Option<String> {
    let is_short = line.len().max(other.len()) <= LONGEST;
    if line == other || !is_short || !look(line).eq(look(other)) {
        return None;
    }
    let pairs = line.chars().zip(other.chars());
    let before: usize = pairs
        .take_while(|(one, other)| one == other)
        .map(|(one, _)| one.len_utf8())
        .sum();
    let (line, other) = (line.get(before..)?, other.get(before..)?);
    let pairs = line.chars().rev().zip(other.chars().rev());
    let after: usize = pairs
        .take_while(|(one, other)| one == other)
        .map(|(one, _)| one.len_utf8())
        .sum();
    let part = line.get(..line.len().checked_sub(after)?)?;
    (!part.is_empty()).then(|| describe(part))
}

/// Name the characters of a part.
fn describe(part: &str) -> String {
    let mut groups: Vec<(char, usize)> = Vec::new();
    for character in part.chars() {
        match groups.last_mut() {
            Some((last, count)) if *last == character => *count = count.saturating_add(1),
            _ => groups.push((character, 1)),
        }
    }
    let names = groups.iter().take(MOST_NAMES).map(|(character, count)| {
        let (one, many) = match character {
            ' ' => ("space".to_owned(), "spaces".to_owned()),
            '\t' => ("tab".to_owned(), "tabs".to_owned()),
            '\u{A0}' => ("no-break space".to_owned(), "no-break spaces".to_owned()),
            _ => {
                let code = format!("U+{:04X}", u32::from(*character));
                (code.clone(), code)
            }
        };
        match count {
            1 => one,
            count => format!("{count} {many}"),
        }
    });
    let mut names: Vec<String> = names.collect();
    if groups.len() > MOST_NAMES {
        names.push("…".to_owned());
    }
    names.join(", ")
}

#[cfg(test)]
mod tests;
