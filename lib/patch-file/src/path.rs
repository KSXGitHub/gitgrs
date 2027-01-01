use bstr::ByteSlice;
use gitgrs_git::RepoPath;
use std::fmt::Write;

/// `path` after `prefix`, in quotes and with escapes if it holds a byte that could be
/// taken for something else.
pub(crate) fn quoted(prefix: &str, path: &RepoPath) -> String {
    let path = path.as_bstr();
    match path.to_str() {
        Ok(plain) if path.iter().copied().all(is_plain) => format!("{prefix}{plain}"),
        _ => {
            let mut text = format!(r#""{prefix}"#);
            for byte in path.iter().copied() {
                escape(&mut text, byte);
            }
            text.push('"');
            text
        }
    }
}

fn is_plain(byte: u8) -> bool {
    matches!(byte, b' '..=b'~') && !matches!(byte, b'"' | b'\\')
}

fn escape(text: &mut String, byte: u8) {
    match byte {
        b'\t' => text.push_str(r"\t"),
        b'\n' => text.push_str(r"\n"),
        b'"' => text.push_str(r#"\""#),
        b'\\' => text.push_str(r"\\"),
        _ if is_plain(byte) => text.push(byte.into()),
        _ => {
            // Writing to a `String` cannot fail.
            let _ = write!(text, r"\{byte:03o}");
        }
    }
}

#[cfg(test)]
mod tests;
