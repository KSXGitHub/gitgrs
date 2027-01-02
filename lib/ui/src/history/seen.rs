use crate::theme::ROW_HEIGHT;
use gitgrs_git::CommitId;
use gitgrs_history::{CommitRow, History};

/// How many commits are looked for, in case the first ones are no longer in the list.
const COMMITS: usize = 16;
/// How many rows fill every screen.
const SCREENFUL: usize = 200;

/// The first commits on screen, which keep their place when the list is loaded again.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    commits: Vec<CommitId>,
    /// How much of the first row is above the screen.
    hidden: u64,
}

fn height(rows: usize) -> u64 {
    (rows as u64).saturating_mul(ROW_HEIGHT.into())
}

impl Seen {
    /// What is on screen of a list that is scrolled to `top`. Nothing at the very top, where
    /// new commits are to appear.
    pub(crate) fn new(history: &History, top: u64) -> Self {
        if top == 0 {
            return Self::default();
        }
        let first = top.checked_div(ROW_HEIGHT.into()).unwrap_or_default();
        let first = usize::try_from(first).unwrap_or(usize::MAX);
        let rows = first..first.saturating_add(COMMITS);
        let commits = rows.map_while(|row| history.commit(CommitRow(row)));
        Self {
            commits: commits.map(|commit| commit.id).collect(),
            hidden: top.saturating_sub(height(first)),
        }
    }

    /// The first of the commits that a list has: which one it is, and its row there.
    fn find(&self, history: &History) -> Option<(usize, CommitRow)> {
        let mut commits = self.commits.iter().enumerate();
        commits.find_map(|(index, commit)| Some((index, history.position(*commit)?)))
    }

    /// Whether the commits can have their place in a list that may not be complete yet.
    pub(super) fn fits_in(&self, history: &History) -> bool {
        self.commits.is_empty()
            || self.find(history).is_some_and(|(_, row)| {
                let end = row.0.saturating_add(SCREENFUL);
                end <= history.row_count()
            })
    }

    /// How far a list has to be scrolled for the commits to keep their place.
    pub(super) fn top_in(&self, history: &History) -> Option<u64> {
        let (index, row) = self.find(history)?;
        let top = height(row.0).saturating_add(self.hidden);
        Some(top.saturating_sub(height(index)))
    }
}
