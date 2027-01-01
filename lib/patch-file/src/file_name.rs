/// The most that a file system takes, without the number and the extension.
const LONGEST_STEM: usize = 240;

/// What to call the patch of a commit with this subject.
#[must_use]
pub fn file_name(subject: &str) -> String {
    let mut stem = String::new();
    for letter in subject.chars() {
        let kept = match letter {
            ' ' => '-',
            '_' | '-' => letter,
            _ if letter.is_alphanumeric() => letter,
            _ => continue,
        };
        if stem.len().saturating_add(kept.len_utf8()) > LONGEST_STEM {
            break;
        }
        stem.push(kept);
    }
    format!("0001-{stem}.patch")
}

#[cfg(test)]
mod tests;
