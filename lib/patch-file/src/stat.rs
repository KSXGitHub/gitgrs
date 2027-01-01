use crate::file::{Content, FilePatch};
use gitgrs_diff::LineStat;
use std::io::{self, Write};

/// How many signs stand for the lines of the file with the most changes.
const WIDEST_GRAPH: u32 = 40;

/// How wide the column of the names gets. Only a longer name goes beyond it, and a width of
/// more than `u16::MAX` would be a panic.
const WIDEST_LABELS: usize = 200;

/// How much each file has changed.
pub(crate) struct Stat(Vec<Entry>);

struct Entry {
    label: String,
    change: Change,
}

enum Change {
    Lines(LineStat),
    Bytes { old: usize, new: usize },
}

impl Stat {
    pub(crate) fn of(files: &[FilePatch]) -> Self {
        let entry = |file: &FilePatch| Entry {
            label: file.label(),
            change: match &file.content {
                Content::Binary { old, new } => Change::Bytes {
                    old: old.len(),
                    new: new.len(),
                },
                Content::Same | Content::Text { .. } => Change::Lines(file.line_stat()),
            },
        };
        Self(files.iter().map(entry).collect())
    }

    pub(crate) fn write(&self, output: &mut impl Write) -> io::Result<()> {
        let Self(entries) = self;
        let width = |entry: &Entry| entry.label.chars().count();
        let width = entries.iter().map(width).max().unwrap_or_default();
        let width = width.min(WIDEST_LABELS);
        let most = self.lines().map(LineStat::total).max().unwrap_or_default();
        for entry in entries {
            write!(output, " {:<width$} | ", entry.label)?;
            match entry.change {
                Change::Lines(stat) => {
                    let sign = |sign: &str, lines| sign.repeat(scaled(lines, most) as usize);
                    let (added, removed) = (sign("+", stat.added), sign("-", stat.removed));
                    writeln!(output, "{} {added}{removed}", stat.total())?;
                }
                Change::Bytes { old, new } => writeln!(output, "Bin {old} -> {new} bytes")?,
            }
        }
        let total = self.lines().fold(LineStat::default(), LineStat::plus);
        let files = counted(entries.len() as u64, "file");
        let added = counted(total.added.into(), "insertion");
        let removed = counted(total.removed.into(), "deletion");
        writeln!(output, " {files} changed, {added}(+), {removed}(-)\n")
    }

    fn lines(&self) -> impl Iterator<Item = LineStat> {
        self.0.iter().filter_map(|entry| match entry.change {
            Change::Lines(stat) => Some(stat),
            Change::Bytes { .. } => None,
        })
    }
}

fn counted(count: u64, noun: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{ending}")
}

/// How many signs stand for `lines`, where the widest graph stands for `most`. Any line at
/// all gets one.
fn scaled(lines: u32, most: u32) -> u32 {
    if most <= WIDEST_GRAPH || lines == 0 {
        return lines;
    }
    let signs = u64::from(lines).saturating_mul(WIDEST_GRAPH.into());
    let signs = signs.checked_div(most.into()).unwrap_or_default();
    // No more than `WIDEST_GRAPH`, because `lines` is no more than `most`.
    (signs as u32).max(1)
}

#[cfg(test)]
mod tests;
