use crate::{binary::write_literal, path::quoted};
use derive_more::Display;
use gitgrs_diff::{HeadingRule, LineStat, Text, Whitespace, compare, hunks, write_hunks};
use gitgrs_git::{
    ChangeKind, FileChange, FileVersion, GitResult, Repository, Source, looks_binary,
};
use std::io::{self, Write};

/// What a patch says about one file.
pub(crate) struct FilePatch {
    change: FileChange,
    pub(crate) content: Content,
}

pub(crate) enum Content {
    /// The mode or the name has changed, if anything.
    Same,
    Text {
        old: Text,
        new: Text,
    },
    Binary {
        old: Vec<u8>,
        new: Vec<u8>,
    },
}

/// A change as the patches that describe it: a file that turned into a link is deleted and
/// then added.
pub(crate) fn separate(change: &FileChange) -> Vec<FileChange> {
    if change.kind() != ChangeKind::TypeChanged {
        return vec![change.clone()];
    }
    let deleted = FileChange {
        new: None,
        ..change.clone()
    };
    let added = FileChange {
        old: None,
        ..change.clone()
    };
    vec![deleted, added]
}

impl FilePatch {
    pub(crate) fn read(repository: &Repository, change: FileChange) -> GitResult<Self> {
        let source = |version: &FileVersion| version.source;
        let content = if change.old.as_ref().map(source) == change.new.as_ref().map(source) {
            Content::Same
        } else {
            let read = |version: Option<&FileVersion>| match version {
                Some(version) => repository.raw_content(version),
                None => Ok(Vec::new()),
            };
            Content::of(read(change.old.as_ref())?, read(change.new.as_ref())?)
        };
        Ok(Self { change, content })
    }

    /// The path to show, with the one it had if that is another one.
    pub(crate) fn label(&self) -> String {
        let path = self.change.path().map(ToString::to_string);
        let path = path.unwrap_or_default();
        match self.change.renamed_from() {
            Some(old) => format!("{old} => {path}"),
            None => path,
        }
    }

    pub(crate) fn line_stat(&self) -> LineStat {
        match &self.content {
            Content::Text { old, new } => LineStat::of(&compare(old, new, Whitespace::Compare)),
            Content::Same | Content::Binary { .. } => LineStat::default(),
        }
    }

    pub(crate) fn write(&self, output: &mut impl Write, context: u32) -> io::Result<()> {
        self.write_header(output)?;
        match &self.content {
            Content::Same => Ok(()),
            Content::Binary { old, new } => {
                writeln!(output, "GIT binary patch")?;
                write_literal(output, new)?;
                write_literal(output, old)
            }
            Content::Text { old, new } => {
                let blocks = compare(old, new, Whitespace::Compare);
                if blocks.is_empty() {
                    // One that is empty is described by its header alone.
                    return Ok(());
                }
                self.write_names(output)?;
                let hunks = hunks(old, &blocks, context, &HeadingRule::default());
                write_hunks(output, (old, new), &hunks, &blocks)
            }
        }
    }

    fn write_header(&self, output: &mut impl Write) -> io::Result<()> {
        let (old, new) = (self.change.old.as_ref(), self.change.new.as_ref());
        let Some((before, after)) = old.or(new).zip(new.or(old)) else {
            return Ok(());
        };
        let (from, to) = (quoted("a/", &before.path), quoted("b/", &after.path));
        writeln!(output, "diff --git {from} {to}")?;
        match (old, new) {
            (None, Some(new)) => writeln!(output, "new file mode {}", new.mode.octal())?,
            (Some(old), None) => writeln!(output, "deleted file mode {}", old.mode.octal())?,
            _ => {}
        }
        if let Some((old, new)) = self.change.mode_change() {
            writeln!(output, "old mode {}\nnew mode {}", old.octal(), new.octal())?;
        }
        if before.path != after.path {
            let verb = if self.change.is_copy {
                "copy"
            } else {
                "rename"
            };
            writeln!(output, "{verb} from {}", quoted("", &before.path))?;
            writeln!(output, "{verb} to {}", quoted("", &after.path))?;
        }
        if !matches!(self.content, Content::Same) {
            let id = |version| ContentId::of(version, before.source);
            let (from, to) = (id(old), id(new));
            write!(output, "index {from}..{to}")?;
            if before.mode == after.mode && old.is_some() && new.is_some() {
                write!(output, " {}", after.mode.octal())?;
            }
            writeln!(output)?;
        }
        Ok(())
    }

    fn write_names(&self, output: &mut impl Write) -> io::Result<()> {
        let name = |prefix, version: Option<&FileVersion>| match version {
            Some(version) => {
                let name = quoted(prefix, &version.path);
                // Otherwise the name would end at the blank.
                let end = if name.contains(' ') { "\t" } else { "" };
                format!("{name}{end}")
            }
            None => "/dev/null".to_owned(),
        };
        writeln!(output, "--- {}", name("a/", self.change.old.as_ref()))?;
        writeln!(output, "+++ {}", name("b/", self.change.new.as_ref()))
    }
}

/// Write the change of a file from `old` to `new`, whatever its two versions hold, in a form
/// that `git apply` reads.
///
/// # Errors
///
/// Whatever `output` fails with.
pub fn write_change(
    output: &mut impl Write,
    change: &FileChange,
    (old, new): (&Text, &Text),
    context: u32,
) -> io::Result<()> {
    let patch = FilePatch {
        change: change.clone(),
        content: Content::Same,
    };
    patch.write_header(output)?;
    let blocks = compare(old, new, Whitespace::Compare);
    if blocks.is_empty() {
        return Ok(());
    }
    patch.write_names(output)?;
    write_hunks(
        output,
        (old, new),
        &hunks(old, &blocks, context, &HeadingRule::default()),
        &blocks,
    )
}

/// Write the change of a file whose versions hold these bytes, in a form that `git apply`
/// reads. Where a version is absent, its bytes do not matter.
///
/// # Errors
///
/// Whatever `output` fails with.
pub fn write_content(
    output: &mut impl Write,
    change: &FileChange,
    (old, new): (&[u8], &[u8]),
    context: u32,
) -> io::Result<()> {
    for change in separate(change) {
        let bytes = |version: Option<&FileVersion>, bytes: &[u8]| {
            version.map(|_| bytes.to_owned()).unwrap_or_default()
        };
        let old = bytes(change.old.as_ref(), old);
        let new = bytes(change.new.as_ref(), new);
        let content = if old == new && change.old.is_some() == change.new.is_some() {
            Content::Same
        } else {
            Content::of(old, new)
        };
        FilePatch { change, content }.write(output, context)?;
    }
    Ok(())
}

impl Content {
    fn of(old: Vec<u8>, new: Vec<u8>) -> Self {
        if looks_binary(&old) || looks_binary(&new) {
            return Self::Binary { old, new };
        }
        match (Text::try_from(old.clone()), Text::try_from(new.clone())) {
            (Ok(old), Ok(new)) => Self::Text { old, new },
            _ => Self::Binary { old, new },
        }
    }
}

/// The id of the content of a file, or as many zeros.
#[derive(Display)]
struct ContentId(String);

impl ContentId {
    fn of(version: Option<&FileVersion>, like: Source) -> Self {
        let id = |source| match source {
            Source::Blob(blob) => blob.to_string(),
            Source::Commit(commit) => commit.to_string(),
            Source::WorkDir => String::new(),
        };
        Self(match version {
            Some(version) => id(version.source),
            None => "0".repeat(id(like).len()),
        })
    }
}
