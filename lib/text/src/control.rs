use std::borrow::Cow;

/// Whether a character shows as nothing, or moves the characters around it.
///
/// The ones that join letters or keep them apart are left out, because writing needs them.
#[must_use]
pub fn is_hidden(character: char) -> bool {
    let changes_order = matches!(
        character,
        '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}',
    );
    let ends_line = matches!(character, '\u{2028}' | '\u{2029}');
    let is_empty = matches!(
        character,
        '\u{AD}'
            | '\u{180E}'
            | '\u{200B}'
            | '\u{2060}'..='\u{2064}'
            | '\u{206A}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{FFA0}',
    );
    character.is_control() || changes_order || ends_line || is_empty
}

/// Spell out the control characters of a name, such as `\n` for a line break, so that it is on one
/// line and does not look like another name.
#[must_use]
pub fn spell_controls(name: &str) -> Cow<'_, str> {
    spell(name, is_hidden)
}

/// Do what [`spell_controls`] does for the names in a text of several lines, which stay lines.
#[must_use]
pub fn spell_controls_in_lines(text: &str) -> Cow<'_, str> {
    let is_spelled = |character| is_hidden(character) && !matches!(character, '\n' | '\r' | '\t');
    spell(text, is_spelled)
}

fn spell(text: &str, is_spelled: impl Fn(char) -> bool) -> Cow<'_, str> {
    if !text.contains(&is_spelled) {
        return text.into();
    }
    let mut spelled = String::new();
    for character in text.chars() {
        if is_spelled(character) {
            spelled.extend(character.escape_default());
        } else {
            spelled.push(character);
        }
    }
    spelled.into()
}

#[cfg(test)]
mod tests;
