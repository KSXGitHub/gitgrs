use crate::{CommitId, GitResult, RepoPath, Repository};
use bstr::{BString, ByteSlice};
use gix::{ObjectId, objs::tree::EntryMode};
use std::collections::BTreeMap;

/// Files and directories that a commit has to change in order to be listed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PathFilter {
    /// Empty for everything.
    pub include: Vec<RepoPath>,
    pub exclude: Vec<RepoPath>,
}

impl PathFilter {
    /// Read paths that are separated by spaces. `:!path` or `:^path` excludes one, and
    /// quotes go around one with spaces.
    #[must_use]
    pub fn parse(text: impl AsRef<[u8]>) -> Self {
        let mut filter = Self::default();
        let mut rest = text.as_ref().trim_start();
        while !rest.is_empty() {
            let (is_excluded, path) = [b":!", b":^"]
                .iter()
                .find_map(|mark| rest.strip_prefix(mark.as_slice()))
                .map(|path| (true, path))
                .unwrap_or((false, rest));
            let (mut path, after) = take_path(path);
            while let Some(below) = path.strip_prefix(b"./") {
                path = below;
            }
            let path = path.trim_with(|sign| sign == '/');
            let list = if is_excluded {
                &mut filter.exclude
            } else {
                &mut filter.include
            };
            if !path.is_empty() {
                list.push(path.into());
            }
            rest = after.trim_start();
        }
        filter
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.include.is_empty() && self.exclude.is_empty()
    }

    fn relevance(&self, path: &[u8]) -> Relevance {
        let covers = |filter: &RepoPath| is_within(path, filter.as_bstr());
        let is_above = |filter: &RepoPath| is_within(filter.as_bstr(), path);
        if self.exclude.iter().any(covers) {
            return Relevance::Nothing;
        }
        if self.include.is_empty() || self.include.iter().any(covers) {
            return if self.exclude.iter().any(is_above) {
                Relevance::ExceptSome
            } else {
                Relevance::Everything
            };
        }
        if self.include.iter().any(is_above) {
            Relevance::OnlySome
        } else {
            Relevance::Nothing
        }
    }
}

/// How much of what is at a path, or below it, the filter asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Relevance {
    Nothing,
    Everything,
    /// All but something below it.
    ExceptSome,
    /// Only something below it.
    OnlySome,
}

/// Everything up to the next space, or what is between quotes.
fn take_path(input: &[u8]) -> (&[u8], &[u8]) {
    let quoted = input
        .strip_prefix(b"\"")
        .and_then(|rest| rest.split_once_str(b"\""));
    let space = || {
        let mut signs = input.char_indices();
        let (start, end, _) = signs.find(|(_, _, sign)| sign.is_whitespace())?;
        Some((input.get(..start)?, input.get(end..)?))
    };
    quoted.or_else(space).unwrap_or((input, b""))
}

fn is_within(path: &[u8], directory: &[u8]) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
}

/// Tells for one commit after another whether it changes what a filter asks for.
pub struct PathMatcher<'filter> {
    local: gix::Repository,
    filter: &'filter PathFilter,
}

/// What a path names before and after a commit.
#[derive(Default)]
struct Pair {
    old: Option<(EntryMode, ObjectId)>,
    new: Option<(EntryMode, ObjectId)>,
}

impl Pair {
    fn has_file(&self) -> bool {
        let mut entries = self.old.iter().chain(&self.new);
        entries.any(|(mode, _)| !mode.is_tree())
    }
}

/// The id of an entry that is a directory.
fn tree(entry: Option<(EntryMode, ObjectId)>) -> Option<ObjectId> {
    entry.filter(|(mode, _)| mode.is_tree()).map(|(_, id)| id)
}

impl Repository {
    #[must_use]
    pub fn path_matcher<'filter>(&self, filter: &'filter PathFilter) -> PathMatcher<'filter> {
        PathMatcher {
            local: self.local(),
            filter,
        }
    }
}

impl PathMatcher<'_> {
    /// Whether `commit` differs from its first parent in what the filter asks for.
    ///
    /// # Errors
    ///
    /// If one of the two cannot be read.
    pub fn is_match(&self, commit: CommitId, parent: Option<CommitId>) -> GitResult<bool> {
        let tree = |commit: CommitId| -> GitResult<_> {
            let commit = self.local.find_commit(commit.object_id())?;
            Ok(commit.tree_id()?.detach())
        };
        let old = parent.map(tree).transpose()?;
        self.differs(b"", old, Some(tree(commit)?))
    }

    fn differs(
        &self,
        directory: &[u8],
        old: Option<ObjectId>,
        new: Option<ObjectId>,
    ) -> GitResult<bool> {
        if old == new {
            return Ok(false);
        }
        let mut pairs = BTreeMap::<BString, Pair>::new();
        for (path, entry) in self.entries(directory, old)? {
            pairs.entry(path).or_default().old = Some(entry);
        }
        for (path, entry) in self.entries(directory, new)? {
            pairs.entry(path).or_default().new = Some(entry);
        }
        for (path, pair) in pairs {
            if pair.old != pair.new && self.pair_differs(&path, &pair)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// For two entries that are known to differ.
    fn pair_differs(&self, path: &[u8], pair: &Pair) -> GitResult<bool> {
        match self.filter.relevance(path) {
            Relevance::Nothing => Ok(false),
            Relevance::Everything => Ok(true),
            Relevance::ExceptSome if pair.has_file() => Ok(true),
            Relevance::ExceptSome | Relevance::OnlySome => {
                self.differs(path, tree(pair.old), tree(pair.new))
            }
        }
    }

    /// The entries of a directory that matter.
    fn entries(
        &self,
        directory: &[u8],
        tree: Option<ObjectId>,
    ) -> GitResult<Vec<(BString, (EntryMode, ObjectId))>> {
        let mut entries = Vec::new();
        let Some(tree) = tree else {
            return Ok(entries);
        };
        let mut path = BString::from(directory);
        if !directory.is_empty() {
            path.push(b'/');
        }
        let start = path.len();
        for entry in self.local.find_tree(tree)?.iter() {
            let entry = entry?;
            path.truncate(start);
            path.extend_from_slice(entry.filename());
            if self.filter.relevance(&path) != Relevance::Nothing {
                entries.push((path.clone(), (entry.mode(), entry.object_id())));
            }
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests;
