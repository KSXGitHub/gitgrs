use bstr::BStr;
use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

/// The text that `bytes` spell in the `declared` encoding.
///
/// Many a commit declares no encoding and is not UTF-8 either. Such bytes are read as
/// the Western encoding, in which every byte is some character.
pub(crate) fn decode(bytes: &[u8], declared: Option<&BStr>) -> String {
    let encoding = declared
        .and_then(|label| Encoding::for_label(label))
        .unwrap_or(UTF_8);
    encoding
        .decode_without_bom_handling_and_without_replacement(bytes)
        .or_else(|| WINDOWS_1252.decode_without_bom_handling_and_without_replacement(bytes))
        .unwrap_or_else(|| String::from_utf8_lossy(bytes))
        .into_owned()
}

#[cfg(test)]
mod tests;
