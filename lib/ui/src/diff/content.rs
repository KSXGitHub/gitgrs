use crate::picture::format_of;
use gitgrs_diff::{
    Arrangement, Block, Folding, Hunk, Layout, LineStat, Text, Version, Whitespace, compare, hunks,
};
use gitgrs_git::{ChangeKind, Content, ContentReader, FileChange, GitResult};
use pipe_trait::Pipe;
use std::borrow::Cow;

/// What a diff takes into account.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct DiffOptions {
    /// How many unchanged lines to show around a change. All of them if nothing.
    pub(crate) context: Option<u32>,
    pub(crate) whitespace: Whitespace,
}

/// How much of a file has changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Extent {
    Lines(LineStat),
    Binary,
}

/// What there is to see about a file.
#[derive(Debug)]
pub(crate) enum Comparison {
    Text(TextDiff),
    /// Both versions are pictures.
    Picture,
    /// There is no line to show, and this is why.
    Notice(String),
}

/// A text before and after, and what differs.
#[derive(Debug, Default)]
pub(crate) struct TextDiff {
    pub(crate) old: Text,
    pub(crate) new: Text,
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

    /// Whether both compare the same texts.
    pub(crate) fn is_like(&self, other: &Self) -> bool {
        let is_same_text = self.old == other.old && self.new == other.new;
        is_same_text && self.is_converted == other.is_converted
    }

    /// The rows that show it. With `folding`, they are those of the whole file.
    pub(crate) fn layout(&self, arrangement: Arrangement, folding: Option<Folding<'_>>) -> Layout {
        let (hunks, blocks) = (&self.hunks, &self.blocks);
        match folding {
            Some(folding) => Layout::folded(hunks, blocks, arrangement, folding),
            None => Layout::new(hunks, blocks, arrangement),
        }
    }

    fn new(old: Text, new: Text, options: DiffOptions) -> Self {
        let blocks = compare(&old, &new, options.whitespace);
        let context = options.context.unwrap_or(u32::MAX);
        Self {
            hunks: hunks(&old, &blocks, context),
            is_converted: false,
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
        Content::Text(bytes) | Content::Converted(bytes) => Some(bytes),
        Content::Binary { .. } => None,
    }
}

/// Count the lines that differ in a file.
pub(crate) fn measure(
    reader: &mut ContentReader,
    change: &FileChange,
    whitespace: Whitespace,
) -> GitResult<Extent> {
    let (old, new) = reader.read(change)?;
    let text = |content| bytes(content)?.pipe(Text::try_from).ok();
    let (Some(old), Some(new)) = (text(old), text(new)) else {
        return Ok(Extent::Binary);
    };
    let blocks = compare(&old, &new, whitespace);
    Ok(Extent::Lines(LineStat::of(&blocks)))
}

/// Compare the versions of a file.
pub(crate) fn read(
    reader: &mut ContentReader,
    change: &FileChange,
    options: DiffOptions,
) -> GitResult<Comparison> {
    let (old, new) = reader.read(change)?;
    let is_converted = [&old, &new]
        .iter()
        .any(|content| matches!(content, Content::Converted(_)));
    let notice = |text: &str| Ok(Comparison::Notice(text.to_owned()));
    let (Some(old), Some(new)) = (bytes(old), bytes(new)) else {
        return match format_of(change) {
            Some(_) => Ok(Comparison::Picture),
            None => notice("Binary file"),
        };
    };
    let (old, new) = match (Text::try_from(old), Text::try_from(new)) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(error), _) | (_, Err(error)) => return notice(&error.to_string()),
    };
    let diff = TextDiff {
        is_converted,
        ..TextDiff::new(old, new, options)
    };
    if diff.blocks.is_empty() {
        return notice(&explain(change, &diff));
    }
    Ok(Comparison::Text(diff))
}

/// Say what is different about a file whose lines are all the same.
fn explain(change: &FileChange, diff: &TextDiff) -> String {
    let only_whitespace = diff.old != diff.new;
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

#[cfg(test)]
mod tests;
