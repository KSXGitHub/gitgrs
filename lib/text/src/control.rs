use std::borrow::Cow;

/// Whether a character shows as nothing, or moves the characters around it.
fn is_hidden(character: char) -> bool {
    let changes_order = matches!(
        character,
        '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}',
    );
    let ends_line = matches!(character, '\u{2028}' | '\u{2029}');
    character.is_control() || changes_order || ends_line
}

/// Spell out the control characters of a name, such as `\n` for a line break, so that it is on one
/// line and does not look like another name.
#[must_use]
pub fn spell_controls(name: &str) -> Cow<'_, str> {
    if !name.contains(is_hidden) {
        return name.into();
    }
    let mut spelled = String::new();
    for character in name.chars() {
        if is_hidden(character) {
            spelled.extend(character.escape_default());
        } else {
            spelled.push(character);
        }
    }
    spelled.into()
}

#[cfg(test)]
mod tests;
