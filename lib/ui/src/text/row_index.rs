/// A row of a [`TextRows`](super::TextRows), counted from 0.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct RowIndex(pub(crate) usize);

impl RowIndex {
    pub(crate) fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    /// The number that the user knows it by, counted from 1.
    pub(crate) fn number(self) -> usize {
        self.next().0
    }
}
