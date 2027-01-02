use crate::picture::format_of;
use bstr::ByteSlice;
use gitgrs_diff::{
    Arrangement, Block, Folding, HeadingRule, Hunk, Layout, Line, LineStat, Text, Version,
    Whitespace, compare, hunks,
};
use gitgrs_git::{
    ChangeKind, Content, ContentReader, FileChange, FileVersion, GitResult, TextEncoding,
};
use std::borrow::Cow;

/// What a diff takes into account.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct DiffOptions {
    /// How many unchanged lines to show around a change. All of them if nothing.
    pub(crate) context: Option<u32>,
    pub(crate) whitespace: Whitespace,
}

/// How many bytes two versions have at most that are compared before somebody asks for it.
const MOST_BYTES: usize = 32 << 20;
/// How many changed lines are shown at most before somebody asks for it.
pub(super) const MOST_LINES: u32 = 10_000;

/// How much of a file has changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Extent {
    Lines(LineStat),
    Binary,
    /// There is too much of it to count the lines.
    Large,
}

/// What there is to see about a file.
#[derive(Debug)]
pub(crate) enum Comparison {
    Text(TextDiff),
    /// Both versions are pictures.
    Picture,
    /// There is so much to show that it waits until the user asks for it. This says how much.
    Large(String),
    /// There is no line to show, and this is why.
    Notice(String),
}

/// How each version becomes text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Encodings {
    pub(crate) old: TextEncoding,
    pub(crate) new: TextEncoding,
}

/// A text before and after, and what differs.
#[derive(Debug, Default)]
pub(crate) struct TextDiff {
    pub(crate) old: Text,
    pub(crate) new: Text,
    pub(crate) encodings: Encodings,
    pub(crate) blocks: Vec<Block>,
    pub(crate) hunks: Vec<Hunk>,
    /// Whether a program of the user made the text from something else.
    pub(crate) is_converted: bool,
}

impl TextDiff {
    pub(crate) fn text(&self, version: Version) -> &Text {
        match version {
            Version::Old => &self.old,
            Version::New => &self.new,
        }
    }

    pub(crate) fn encoding(&self, version: Version) -> TextEncoding {
        match version {
            Version::Old => self.encodings.old,
            Version::New => self.encodings.new,
        }
    }

    /// What a line says, without its terminator.
    pub(crate) fn line_text(&self, version: Version, line: Line) -> Cow<'_, str> {
        self.encoding(version)
            .decode(self.text(version).line(line).0)
    }

    /// The header of a hunk.
    pub(crate) fn header(&self, hunk: &Hunk) -> String {
        match &*self.encodings.old.decode_cut(&hunk.heading) {
            "" => hunk.to_string(),
            heading => format!("{hunk} {heading}"),
        }
    }

    /// Whether both compare the same texts.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        let is_same_text = self.old == other.old && self.new == other.new;
        is_same_text && self.encodings == other.encodings && self.is_converted == other.is_converted
    }

    /// The rows that show it. With `folding`, they are those of the whole file.
    pub(crate) fn layout(&self, arrangement: Arrangement, folding: Option<Folding<'_>>) -> Layout {
        let (hunks, blocks) = (&self.hunks, &self.blocks);
        match folding {
            Some(folding) => Layout::folded(hunks, blocks, arrangement, folding),
            None => Layout::new(hunks, blocks, arrangement),
        }
    }

    fn new(old: Text, new: Text, options: DiffOptions, rule: &HeadingRule) -> Self {
        let blocks = compare(&old, &new, options.whitespace);
        let context = options.context.unwrap_or(u32::MAX);
        Self {
            hunks: hunks(&old, &blocks, context, rule),
            is_converted: false,
            encodings: Encodings::default(),
            old,
            new,
            blocks,
        }
    }
}

/// The bytes of a text, or nothing for a binary file.
fn bytes(content: Content) -> Option<Vec<u8>> {
    match content {
        Content::Missing => Some(Vec::new()),
        // Some of them have no byte that is unusual for a text.
        Content::Text(bytes) if bytes.starts_with(b"%PDF-") => None,
        Content::Text(bytes) | Content::Converted(bytes) => Some(bytes),
        Content::Binary { .. } | Content::TooLarge { .. } => None,
    }
}

/// How many bytes the file has in a version. Nothing if there is none, or if only what a
/// program has made of it is known.
fn size(content: &Content) -> Option<u64> {
    match content {
        Content::Missing | Content::Converted(_) => None,
        Content::Text(bytes) => Some(bytes.len() as u64),
        Content::Binary { size } | Content::TooLarge { size } => Some(*size),
    }
}

/// The size of a version that is too large to be looked at.
fn excessive_size(contents: [&Content; 2]) -> Option<u64> {
    let sizes = contents.into_iter().filter_map(|content| match content {
        Content::TooLarge { size } => Some(*size),
        _ => None,
    });
    sizes.max()
}

fn megabytes(size: u64) -> String {
    format!("{} MB", size >> 20)
}

/// Count the lines that differ in a file.
pub(crate) fn measure(
    reader: &mut ContentReader,
    change: &FileChange,
    whitespace: Whitespace,
) -> GitResult<Extent> {
    let (old, new) = reader.read(change)?;
    if excessive_size([&old, &new]).is_some() {
        return Ok(Extent::Large);
    }
    let (Some(old), Some(new)) = (bytes(old), bytes(new)) else {
        return Ok(Extent::Binary);
    };
    if old.len().saturating_add(new.len()) > MOST_BYTES {
        return Ok(Extent::Large);
    }
    let (Ok(old), Ok(new)) = (Text::try_from(old), Text::try_from(new)) else {
        return Ok(Extent::Large);
    };
    let blocks = compare(&old, &new, whitespace);
    Ok(Extent::Lines(LineStat::of(&blocks)))
}

/// Compare the versions of a file. If there is very much to show, that is only done if
/// `is_wanted`.
pub(crate) fn read(
    reader: &mut ContentReader,
    change: &FileChange,
    options: DiffOptions,
    is_wanted: bool,
) -> GitResult<Comparison> {
    let (old, new) = reader.read(change)?;
    let excessive_size = excessive_size([&old, &new]);
    let is_converted = [&old, &new]
        .iter()
        .any(|content| matches!(content, Content::Converted(_)));
    let notice = |text: &str| Ok(Comparison::Notice(text.to_owned()));
    let sizes = [&old, &new].map(size);
    let (Some(old), Some(new)) = (bytes(old), bytes(new)) else {
        return match format_of(change) {
            Some(_) => Ok(Comparison::Picture),
            None => match excessive_size {
                Some(size) => {
                    let size = megabytes(size);
                    notice(&format!("The file is too large to be compared: {size}"))
                }
                None => notice(&describe_binary(change, sizes)),
            },
        };
    };
    let size = old.len().saturating_add(new.len());
    if size > MOST_BYTES && !is_wanted {
        let size = megabytes(size as u64);
        return Ok(Comparison::Large(format!(
            "Both versions together have {size}.",
        )));
    }
    let (old, new) = match (Text::try_from(old), Text::try_from(new)) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(error), _) | (_, Err(error)) => return notice(&error.to_string()),
    };
    // The encoding is that of the file, and not of what a program has made of it.
    let encodings = match is_converted {
        true => Encodings::default(),
        false => encodings(reader, change, [&old, &new])?,
    };
    let rule = heading_rule(reader, change)?;
    let diff = TextDiff {
        is_converted,
        encodings,
        ..TextDiff::new(old, new, options, &rule)
    };
    if diff.blocks.is_empty() {
        return notice(&explain(change, diff.old != diff.new));
    }
    let changed = LineStat::of(&diff.blocks).total();
    if changed > MOST_LINES && !is_wanted {
        return Ok(Comparison::Large(format!("{changed} lines differ.")));
    }
    Ok(Comparison::Text(diff))
}

fn encodings(
    reader: &ContentReader,
    change: &FileChange,
    [old, new]: [&Text; 2],
) -> GitResult<Encodings> {
    let encoding = |version: Option<&FileVersion>, text: &Text| match version {
        Some(version) => reader.text_encoding(&version.path, text.bytes()),
        None => Ok(TextEncoding::default()),
    };
    Ok(Encodings {
        old: encoding(change.old.as_ref(), old)?,
        new: encoding(change.new.as_ref(), new)?,
    })
}

/// Which lines head the hunks of a file. A pattern that makes no sense counts as not there.
fn heading_rule(reader: &mut ContentReader, change: &FileChange) -> GitResult<HeadingRule> {
    let Some(source) = reader.heading_source(change)? else {
        return Ok(HeadingRule::default());
    };
    let patterns = source
        .patterns
        .as_ref()
        .map(|patterns| patterns.to_str_lossy());
    let configured = patterns.and_then(|patterns| HeadingRule::parse(&patterns));
    let rule = configured.or_else(|| HeadingRule::of_language(source.driver.to_str().ok()?));
    Ok(rule.unwrap_or_default())
}

/// Say what is different about a file whose lines are all the same.
fn explain(change: &FileChange, only_whitespace: bool) -> String {
    let text: Cow<'_, str> = match (change.mode_change(), change.kind()) {
        (Some((old, new)), _) => {
            format!("The mode changed from {} to {}", old.octal(), new.octal()).into()
        }
        _ if only_whitespace => "Only whitespace changed".into(),
        (None, ChangeKind::Added) => "An empty file was added".into(),
        (None, ChangeKind::Deleted) => "An empty file was deleted".into(),
        (None, ChangeKind::Renamed) => "The content is the same as before".into(),
        (None, _) => "Nothing changed".into(),
    };
    text.into_owned()
}

/// Say what is known about a change of a binary file.
fn describe_binary(change: &FileChange, sizes: [Option<u64>; 2]) -> String {
    let [old, new] = [&change.old, &change.new].map(|version| version.as_ref());
    if old.map(|version| version.source) == new.map(|version| version.source) {
        return explain(change, false);
    }
    match (change.kind(), sizes) {
        (ChangeKind::Added, [_, Some(new)]) => format!("Binary file, {new} bytes, added"),
        (ChangeKind::Deleted, [Some(old), _]) => format!("Binary file, {old} bytes, deleted"),
        (_, [Some(old), Some(new)]) if old == new => {
            format!("Binary file, {old} bytes before and after")
        }
        (_, [Some(old), Some(new)]) => format!("Binary file, {old} -> {new} bytes"),
        _ => "Binary file".to_owned(),
    }
}

#[cfg(test)]
mod tests;
