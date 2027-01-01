use gitgrs_git::{
    CommitId, CommitSummary, GitResult, Identity, PathFilter, PathMatcher, Repository,
};
use regex::{Regex, RegexBuilder, escape};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Which of the commits to list. Every criterion has to hold.
#[derive(Clone, Debug, Default)]
pub struct CommitFilter {
    /// The commits that carry a label, when only those are to be listed.
    pub decorated: Option<Arc<HashSet<CommitId>>>,
    pub paths: PathFilter,
    /// The first second of 1970 and after that counts, by the clock of the committer.
    pub since: Option<i64>,
    /// The last one that counts.
    pub until: Option<i64>,
    pub author: Option<PersonPattern>,
    pub committer: Option<PersonPattern>,
}

/// A regular expression to find in `Name <email>`, whatever the case.
#[derive(Clone, Debug)]
pub struct PersonPattern(Regex);

impl PersonPattern {
    /// `None` if the text is empty. One that is not a regular expression is looked for as it
    /// is.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let build = |pattern: &str| RegexBuilder::new(pattern).case_insensitive(true).build();
        if text.is_empty() {
            return None;
        }
        build(text).or_else(|_| build(&escape(text))).ok().map(Self)
    }

    fn is_match(&self, identity: &Identity) -> bool {
        self.0.is_match(&identity.to_string())
    }
}

impl CommitFilter {
    /// Whether commits are left out, so that the list has gaps.
    #[must_use]
    pub fn is_active(&self) -> bool {
        let has_date = self.since.is_some() || self.until.is_some();
        let has_person = self.author.is_some() || self.committer.is_some();
        has_date || has_person || self.decorated.is_some() || !self.paths.is_empty()
    }
}

/// Applies a filter to one commit after another.
pub(crate) struct Sieve<'filter> {
    filter: &'filter CommitFilter,
    paths: Option<PathMatcher<'filter>>,
    author: People<'filter>,
    committer: People<'filter>,
}

impl<'filter> Sieve<'filter> {
    pub(crate) fn new(repository: &Repository, filter: &'filter CommitFilter) -> Self {
        let has_paths = !filter.paths.is_empty();
        Self {
            filter,
            paths: has_paths.then(|| repository.path_matcher(&filter.paths)),
            author: People::new(filter.author.as_ref()),
            committer: People::new(filter.committer.as_ref()),
        }
    }

    pub(crate) fn keeps(&mut self, commit: &CommitSummary) -> GitResult<bool> {
        let time = commit.committed.seconds;
        let is_in_time = self.filter.since.is_none_or(|since| since <= time)
            && self.filter.until.is_none_or(|until| time <= until);
        let decorated = self.filter.decorated.as_ref();
        let is_kept = is_in_time
            && decorated.is_none_or(|decorated| decorated.contains(&commit.id))
            && self.author.is_match(&commit.author)
            && self.committer.is_match(&commit.committer);
        match &self.paths {
            // The only criterion that has to read something, so it comes last.
            Some(paths) if is_kept => paths.is_match(commit.id, commit.parents.first().copied()),
            _ => Ok(is_kept),
        }
    }
}

/// Remembers who matches, since most histories are the work of few people.
struct People<'filter> {
    pattern: Option<&'filter PersonPattern>,
    known: HashMap<Arc<Identity>, bool>,
}

impl<'filter> People<'filter> {
    fn new(pattern: Option<&'filter PersonPattern>) -> Self {
        Self {
            pattern,
            known: HashMap::new(),
        }
    }

    fn is_match(&mut self, identity: &Arc<Identity>) -> bool {
        let Some(pattern) = self.pattern else {
            return true;
        };
        let known = self.known.entry(Arc::clone(identity));
        *known.or_insert_with_key(|identity| pattern.is_match(identity))
    }
}

#[cfg(test)]
mod tests;
