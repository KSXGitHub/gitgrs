use crate::{Block, Line, LineRange, Text};
use gitgrs_patch::{Change, Direction, Side, patch};
use std::collections::BTreeSet;

/// One of the two texts that are compared.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Version {
    Old,
    New,
}

/// The changed lines that someone picked.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Selection {
    lines: BTreeSet<(Version, Line)>,
}

impl Selection {
    /// Everything that `blocks` change.
    #[must_use]
    pub fn all(blocks: &[Block]) -> Self {
        let mut selection = Self::default();
        for block in blocks {
            selection.insert(Version::Old, block.old);
            selection.insert(Version::New, block.new);
        }
        selection
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    #[must_use]
    pub fn contains(&self, version: Version, line: Line) -> bool {
        self.lines.contains(&(version, line))
    }

    pub fn insert(&mut self, version: Version, lines: LineRange) {
        self.lines.extend(lines.iter().map(|line| (version, line)));
    }

    pub fn remove(&mut self, version: Version, lines: LineRange) {
        for line in lines.iter() {
            self.lines.remove(&(version, line));
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// The old text with the selected changes made, or the new text with them undone.
    #[must_use]
    pub fn patch(&self, old: &Text, new: &Text, blocks: &[Block], direction: Direction) -> Vec<u8> {
        let mut script = Script::default();
        let mut unchanged = Line(0);
        // The lines that are the same may still differ in whitespace that was ignored.
        let base = match direction {
            Direction::Apply => old,
            Direction::Undo => new,
        };
        let in_base = |block: &Block| match direction {
            Direction::Apply => block.old,
            Direction::Undo => block.new,
        };
        for block in blocks {
            let before = LineRange {
                start: unchanged,
                end: in_base(block).start,
            };
            script.push(Side::Both, base, before, |_| false);
            script.push(Side::Old, old, block.old, |line| {
                self.contains(Version::Old, line)
            });
            script.push(Side::New, new, block.new, |line| {
                self.contains(Version::New, line)
            });
            unchanged = in_base(block).end;
        }
        let rest = LineRange {
            start: unchanged,
            end: Line(base.line_count()),
        };
        script.push(Side::Both, base, rest, |_| false);
        patch(
            &script.changes,
            direction,
            &script.selected,
            base.usual_ending(),
        )
    }
}

#[derive(Default)]
struct Script<'text> {
    changes: Vec<Change<'text>>,
    selected: Vec<bool>,
}

impl<'text> Script<'text> {
    fn push(
        &mut self,
        side: Side,
        text: &'text Text,
        lines: LineRange,
        is_selected: impl Fn(Line) -> bool,
    ) {
        let change = |line| Change {
            side,
            line: text.raw_line(line),
        };
        self.changes.extend(lines.iter().map(change));
        self.selected.extend(lines.iter().map(is_selected));
    }
}

#[cfg(test)]
mod tests;
