use crate::{Commit, CommitId, GitError, GitResult, Repository, Role, ancestry::Ends};
use bstr::BStr;
use gitgrs_worker::Cancel;
use std::collections::HashMap;

/// What somebody did to a commit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Contribution {
    pub commit: CommitId,
    pub role: Role,
}

/// Where to look for a [`Contribution`].
#[derive(Clone, Debug)]
pub struct ContributionSearch<'search> {
    pub email: &'search BStr,
    /// Which roles count. The first one is preferred if somebody has several in a commit.
    pub roles: &'search [Role],
    /// A commit that does not count.
    pub except: Option<CommitId>,
    /// How many commits are looked at.
    pub limit: usize,
}

impl ContributionSearch<'_> {
    fn judge(&self, id: CommitId, commit: &Commit) -> Option<Contribution> {
        if self.except == Some(id) {
            return None;
        }
        let mut roles = self.roles.iter().copied();
        let role = roles.find(|role| {
            let person = match role {
                Role::Author => &commit.author,
                Role::Committer => &commit.committer,
            };
            // Forges do not tell capital letters apart either.
            person.identity.email.eq_ignore_ascii_case(self.email)
        })?;
        Some(Contribution { commit: id, role })
    }
}

/// Some of up to 64 histories, each of which is a bit.
type Histories = u64;

/// The bit of each history, in order.
fn bits() -> impl Iterator<Item = Histories> {
    (0..).map(|shift| Histories::from(true) << shift)
}

/// The histories that the commits at the top of them belong to.
fn members(histories: &[Vec<CommitId>]) -> HashMap<CommitId, Histories> {
    let mut members = HashMap::<_, Histories>::new();
    for (tips, bit) in histories.iter().zip(bits()) {
        for tip in tips {
            *members.entry(*tip).or_default() |= bit;
        }
    }
    members
}

/// How many histories one walk can tell apart.
const MOST_HISTORIES: usize = 64;

impl Repository {
    /// Find the newest commit that somebody has made in each of several histories. A history is
    /// what some commits reach. One walk goes through up to 64 of them, because remotes have
    /// most of their commits in common.
    ///
    /// # Errors
    ///
    /// If a history cannot be read, or the job is cancelled.
    pub fn newest_contributions(
        &self,
        search: &ContributionSearch<'_>,
        histories: &[Vec<CommitId>],
        cancel: &Cancel,
    ) -> GitResult<Vec<Option<Contribution>>> {
        let (whole, rest) = histories.as_chunks::<MOST_HISTORIES>();
        let chunks = whole.iter().map(<[_; _]>::as_slice).chain([rest]);
        let found = chunks.map(|chunk| self.contributions_in(search, chunk, cancel));
        let found: Vec<_> = found.collect::<GitResult<_>>()?;
        Ok(found.into_iter().flatten().collect())
    }

    /// Whether some commits reach another one. It is also `false` if that takes more than
    /// `limit` commits.
    ///
    /// # Errors
    ///
    /// If a commit cannot be read, or the job is cancelled.
    pub fn reaches(
        &self,
        tips: &[CommitId],
        commit: CommitId,
        limit: usize,
        cancel: &Cancel,
    ) -> GitResult<bool> {
        let ends = Ends {
            tips: tips.iter().map(|tip| tip.object_id()).collect(),
            hidden: Vec::new(),
        };
        for step in ends.newest_first(&self.local())?.take(limit) {
            if cancel.is_cancelled() {
                return Err(GitError::Cancelled);
            }
            if step?.id == commit.object_id() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn contributions_in(
        &self,
        search: &ContributionSearch<'_>,
        histories: &[Vec<CommitId>],
        cancel: &Cancel,
    ) -> GitResult<Vec<Option<Contribution>>> {
        let local = self.local();
        let mut ahead = members(histories);
        let ends = Ends {
            tips: ahead.keys().map(|tip| tip.object_id()).collect(),
            hidden: Vec::new(),
        };
        let reader = self.commit_reader();
        let mut found = vec![None; histories.len()];
        for step in ends.newest_first(&local)?.take(search.limit) {
            if cancel.is_cancelled() {
                return Err(GitError::Cancelled);
            }
            if found.iter().all(Option::is_some) {
                break;
            }
            let step = step?;
            let id = CommitId::from(step.id);
            let members = ahead.remove(&id).unwrap_or_default();
            for parent in step.parent_ids {
                *ahead.entry(parent.into()).or_default() |= members;
            }
            let contribution = search.judge(id, &reader.read(id)?);
            for (place, bit) in found.iter_mut().zip(bits()) {
                if members & bit != 0 {
                    *place = place.or(contribution);
                }
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests;
