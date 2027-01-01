use crate::{LineRange, Text};
use gix_imara_diff::{Algorithm, Diff, InternedInput, Interner};
use std::hash::{Hash, Hasher};

/// Lines of the old text that lines of the new one took the place of. Either part can be
/// empty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Block {
    pub old: LineRange,
    pub new: LineRange,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Whitespace {
    #[default]
    Compare,
    /// Lines that differ in whitespace alone count as equal.
    Ignore,
}

/// How many lines a difference adds and removes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LineStat {
    pub added: u32,
    pub removed: u32,
}

impl LineStat {
    #[must_use]
    pub fn of(blocks: &[Block]) -> Self {
        let mut stat = Self::default();
        for block in blocks {
            stat.added = stat.added.saturating_add(block.new.len());
            stat.removed = stat.removed.saturating_add(block.old.len());
        }
        stat
    }

    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            added: self.added.saturating_add(other.added),
            removed: self.removed.saturating_add(other.removed),
        }
    }

    #[must_use]
    pub fn total(self) -> u32 {
        self.added.saturating_add(self.removed)
    }
}

/// The blocks that turn `old` into `new`, in order.
#[must_use]
pub fn compare(old: &Text, new: &Text, whitespace: Whitespace) -> Vec<Block> {
    match whitespace {
        Whitespace::Compare => blocks_of(old, new, |line| line),
        Whitespace::Ignore => blocks_of(old, new, Squeezed),
    }
}

fn blocks_of<'text, Token: AsRef<[u8]> + Eq + Hash>(
    old: &'text Text,
    new: &'text Text,
    token: impl Fn(&'text [u8]) -> Token,
) -> Vec<Block> {
    let mut input = InternedInput {
        before: Vec::new(),
        after: Vec::new(),
        interner: Interner::new(old.line_count() as usize),
    };
    input.update_before(old.all_lines().iter().map(|line| token(old.raw_line(line))));
    input.update_after(new.all_lines().iter().map(|line| token(new.raw_line(line))));
    // The histogram takes time that is quadratic in the number of changes.
    let mut diff = Diff::compute(Algorithm::Myers, &input);
    diff.postprocess_lines(&input);
    diff.hunks()
        .map(|hunk| Block {
            old: hunk.before.into(),
            new: hunk.after.into(),
        })
        .collect()
}

/// A line that equals any other with the same bytes between its whitespace.
struct Squeezed<'text>(&'text [u8]);

impl Squeezed<'_> {
    fn visible(&self) -> impl Iterator<Item = u8> {
        self.0
            .iter()
            .copied()
            .filter(|byte| !byte.is_ascii_whitespace())
    }
}

impl AsRef<[u8]> for Squeezed<'_> {
    fn as_ref(&self) -> &[u8] {
        self.0
    }
}

impl PartialEq for Squeezed<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.visible().eq(other.visible())
    }
}

impl Eq for Squeezed<'_> {}

impl Hash for Squeezed<'_> {
    fn hash<State: Hasher>(&self, state: &mut State) {
        self.visible().for_each(|byte| state.write_u8(byte));
    }
}

#[cfg(test)]
mod tests;
