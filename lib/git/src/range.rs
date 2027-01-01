use crate::{CommitId, GitResult, Repository};
use bstr::{BString, ByteSlice};

/// The commits between two revisions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Range {
    pub left: BString,
    pub right: BString,
    pub kind: RangeKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RangeKind {
    /// What the right one has and the left one lacks, written `left..right`.
    Difference,
    /// What only one of them has, written `left...right`.
    Symmetric {
        /// List the commits where their histories part as well.
        with_merge_bases: bool,
    },
}

/// Where a walk begins, and what it does not show.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WalkEnds {
    pub tips: Vec<CommitId>,
    pub hidden: Vec<CommitId>,
}

impl Repository {
    /// # Errors
    ///
    /// If one of the revisions does not name a commit, or something cannot be read.
    pub fn range(&self, range: &Range) -> GitResult<WalkEnds> {
        let left = self.resolve(range.left.as_bstr())?;
        let right = self.resolve(range.right.as_bstr())?;
        let RangeKind::Symmetric { with_merge_bases } = range.kind else {
            return Ok(WalkEnds {
                tips: vec![right],
                hidden: vec![left],
            });
        };
        let local = self.local();
        let bases = local.merge_bases_many(left.object_id(), &[right.object_id()])?;
        let mut hidden = Vec::new();
        for base in bases {
            let base = CommitId::from(base.detach());
            if with_merge_bases {
                hidden.extend(self.commit(base)?.parents);
            } else {
                hidden.push(base);
            }
        }
        Ok(WalkEnds {
            tips: vec![left, right],
            hidden,
        })
    }
}

#[cfg(test)]
mod tests;
