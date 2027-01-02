use crate::{GitResult, RepoPath, Repository, regular_file::check_git_files};
use bstr::{BStr, ByteSlice};
use encoding_rs::{Encoding, WINDOWS_1252};
use gix::{filter::plumbing::encoding, worktree::stack::state::attributes::Source};
use std::borrow::Cow;

/// The attribute and the option with which git lets a GUI know how to show a file.
const ATTRIBUTE: &str = "encoding";
const OPTION: &str = "gui.encoding";
/// The attribute for what a file is in the working directory. Git stores UTF-8 for it, but what
/// was committed before somebody set it is often still in that encoding.
const STORED_AS_UTF8: &str = "working-tree-encoding";

/// The text that `bytes` spell in the `declared` encoding.
pub(crate) fn decode(bytes: &[u8], declared: Option<&BStr>) -> String {
    let encoding = TextEncoding {
        declared: declared.and_then(Known::named),
        fallback: None,
    };
    encoding.decode(bytes).into_owned()
}

/// How to turn bytes into text.
///
/// Many a text declares no encoding and is not UTF-8 either. Such bytes are read as the
/// Western encoding, in which every byte is some character.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TextEncoding {
    /// What the bytes are said to be in.
    declared: Option<Known>,
    /// What bytes that are not UTF-8 are in, if something says so.
    fallback: Option<Known>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Known {
    /// An encoding of the web, which has more characters than the one that git means.
    Web(&'static Encoding),
    /// One that only git has, or that has another name there.
    Git(encoding::Encoding),
}

impl Known {
    fn named(label: &BStr) -> Option<Self> {
        let of_git = || encoding::Encoding::for_label(label).map(Self::Git);
        Encoding::for_label(label).map(Self::Web).or_else(of_git)
    }

    /// Nothing if some of the bytes are no text in this encoding.
    fn decode(self, bytes: &[u8]) -> Option<Cow<'_, str>> {
        match self {
            Self::Web(encoding) => {
                encoding.decode_without_bom_handling_and_without_replacement(bytes)
            }
            Self::Git(encoding) => {
                let text = encoding::convert(bytes, encoding, encoding::Encoding::Utf8).ok()?;
                String::from_utf8(text).ok().map(Cow::Owned)
            }
        }
    }

    /// Whether a line break is a byte of its own, so that each line can be read by itself.
    fn has_lines(self) -> bool {
        match self {
            // The others, such as UTF-16, can only be read.
            Self::Web(encoding) => encoding.output_encoding() == encoding,
            Self::Git(encoding) => !encoding.name().starts_with("UTF-"),
        }
    }
}

impl TextEncoding {
    #[must_use]
    pub fn decode<'bytes>(&self, bytes: &'bytes [u8]) -> Cow<'bytes, str> {
        let as_utf8 = || str::from_utf8(bytes).ok().map(Cow::Borrowed);
        let known = |known: Option<Known>| known.and_then(|known| known.decode(bytes));
        known(self.declared)
            .or_else(as_utf8)
            .or_else(|| known(self.fallback))
            .or_else(|| Known::Web(WINDOWS_1252).decode(bytes))
            .unwrap_or_else(|| String::from_utf8_lossy(bytes))
    }

    /// The text of bytes that may end within a character, without that one.
    #[must_use]
    pub fn decode_cut<'bytes>(&self, bytes: &'bytes [u8]) -> Cow<'bytes, str> {
        let shorter = |cut: usize| bytes.get(..bytes.len().checked_sub(cut)?);
        let declared = self.declared.and_then(|known| {
            let mut candidates = (0..=3).filter_map(shorter);
            candidates.find_map(|bytes| known.decode(bytes))
        });
        declared.unwrap_or_else(|| self.decode(bytes))
    }
}

/// How to show the content of a file, which is `bytes`.
pub(crate) fn encoding_of(
    local: &gix::Repository,
    path: &RepoPath,
    bytes: &[u8],
) -> GitResult<TextEncoding> {
    // Any encoding reads these in the same way.
    let is_plain = |byte: &u8| byte.is_ascii() && *byte != b'\x1b';
    if bytes.iter().all(is_plain) {
        return Ok(TextEncoding::default());
    }
    check_git_files(local)?;
    let source = match local.workdir() {
        Some(_) => Source::WorktreeThenIdMapping,
        None => Source::IdMapping,
    };
    let index = local.index_or_load_from_head_or_empty()?;
    let mut attributes = local.attributes_only(&index, source)?;
    let mut found = attributes.selected_attribute_matches([ATTRIBUTE, STORED_AS_UTF8]);
    let entry = attributes.at_entry(path.as_bstr(), None)?;
    entry.matching_attributes(&mut found);
    let value = |name: &str| {
        let mut found = found.iter_selected();
        let found = found.find(|found| found.assignment.name.as_str() == name)?;
        named_with_lines(found.assignment.state.as_bstr()?)
    };
    let configured = || {
        let value = local.config_snapshot().string(OPTION)?;
        named_with_lines(value.as_bstr())
    };
    Ok(TextEncoding {
        declared: value(ATTRIBUTE).or_else(configured),
        fallback: value(STORED_AS_UTF8),
    })
}

fn named_with_lines(label: &BStr) -> Option<Known> {
    Known::named(label).filter(|known| known.has_lines())
}

impl Repository {
    /// How to show the content of a file, which is `bytes`.
    ///
    /// # Errors
    ///
    /// If the attributes cannot be read.
    pub fn text_encoding(&self, path: &RepoPath, bytes: &[u8]) -> GitResult<TextEncoding> {
        encoding_of(&self.local(), path, bytes)
    }
}

#[cfg(test)]
mod tests;
