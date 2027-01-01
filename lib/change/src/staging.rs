use crate::{
    ChangeError, ChangeResult,
    content::{Content, Staged},
    filters::{Blob, FileOnDisk, Filters},
    head::Head,
    index::{LockedIndex, entries_below, is_skipped, staged_entry},
    sparse,
    transition::check,
    tree::TreeReader,
    worktree::{Occupant, Worktree, parents},
};
use gitgrs_git::{CommitId, RepoPath, Repository};
use gitgrs_host::Host;
use gitgrs_worker::Cancel;
use gix::index::{
    State,
    entry::{Mode, Stage, Stat},
};
use std::collections::BTreeMap;

/// Make the index hold what the working directory does at each path, which settles
/// a conflict there.
///
/// A file that is gone is staged as deleted, and a submodule as the commit that it
/// has checked out. Either all paths are staged or none.
pub fn stage(repository: &Repository, paths: &[RepoPath], cancel: &Cancel) -> ChangeResult<()> {
    let local = repository.local();
    let mut index = LockedIndex::acquire(&local)?;
    let mut reader = Reader::new(&local, index.state())?;
    let mut staged = BTreeMap::new();
    let mut stats = Vec::new();
    for path in paths {
        check(cancel)?;
        match reader.read(path)? {
            Found::AsStaged => {}
            Found::Nothing => {
                staged.insert(path.clone(), Staged::Nothing);
            }
            Found::Content(content, stat) => {
                staged.insert(path.clone(), Staged::Content(content));
                stats.extend(stat.map(|stat| (path, stat)));
            }
        }
    }
    displace(index.state(), &mut staged);
    index.stage(&staged);
    for (path, stat) in stats {
        index.record_stat(path, stat);
    }
    index.commit::<Host>(&local)
}

/// Make the index hold what the commit that is checked out does at each path, and
/// leave the files alone.
pub fn unstage(repository: &Repository, paths: &[RepoPath], cancel: &Cancel) -> ChangeResult<()> {
    let local = repository.local();
    let mut index = LockedIndex::acquire(&local)?;
    let mut committed = TreeReader::new(&local, Head::read(&local)?.tree(&local)?);
    let mut staged = BTreeMap::new();
    for path in paths {
        check(cancel)?;
        staged.insert(path.clone(), Staged::of(committed.file(path)?));
    }
    replace_staged(&local, &mut index, staged)?;
    check(cancel)?;
    index.commit::<Host>(&local)
}

/// Make the index say that a submodule is at a commit, whatever it has checked out.
pub fn record_submodule(
    repository: &Repository,
    path: &RepoPath,
    commit: CommitId,
) -> ChangeResult<()> {
    let local = repository.local();
    Worktree::of(&local)?.check_name(path, Mode::COMMIT)?;
    let mut index = LockedIndex::acquire(&local)?;
    let content = Content {
        mode: Mode::COMMIT,
        id: commit.object_id(),
    };
    let staged = BTreeMap::from([(path.clone(), Staged::Content(content))]);
    replace_staged(&local, &mut index, staged)?;
    index.commit::<Host>(&local)
}

/// Make the index, in memory, hold what is given, whatever the files hold.
pub(crate) fn replace_staged(
    local: &gix::Repository,
    index: &mut LockedIndex,
    mut staged: BTreeMap<RepoPath, Staged>,
) -> ChangeResult<()> {
    displace(index.state(), &mut staged);
    let new = staged.iter().filter_map(|(path, staged)| match staged {
        Staged::Content(content) if staged_entry(index.state(), path.as_bstr()).is_none() => {
            Some((path, content.mode))
        }
        _ => None,
    });
    let skipped = sparse::left_out(local, new)?;
    index.stage(&staged);
    for path in &skipped {
        index.skip_worktree(path);
    }
    index.refresh(local, staged.keys())
}

/// Take out what cannot be in the index next to the new entries: a file where they
/// need a directory, and the other way around.
pub(crate) fn displace(index: &State, staged: &mut BTreeMap<RepoPath, Staged>) {
    let added: Vec<RepoPath> = staged
        .iter()
        .filter(|(_, staged)| **staged != Staged::Nothing)
        .map(|(path, _)| path.clone())
        .collect();
    for path in &added {
        let below = entries_below(index, path)
            .iter()
            .map(|entry| RepoPath::from(entry.path(index)));
        let above = parents(path).filter(|parent| index.entry_range(parent.as_bstr()).is_some());
        for displaced in above.chain(below) {
            staged.entry(displaced).or_insert(Staged::Nothing);
        }
    }
}

/// What the working directory has at a path, as the index would hold it.
pub(crate) enum Found {
    /// Something that says nothing new about the index.
    AsStaged,
    Nothing,
    /// There is no stat data to record for a submodule.
    Content(Content, Option<Stat>),
}

pub(crate) struct Reader<'run> {
    worktree: Worktree,
    filters: Filters<'run>,
    index: &'run State,
}

impl<'run> Reader<'run> {
    pub(crate) fn new(local: &'run gix::Repository, index: &'run State) -> ChangeResult<Self> {
        Ok(Self {
            worktree: Worktree::of(local)?,
            filters: Filters::of_worktree(local, index)?,
            index,
        })
    }

    pub(crate) fn read(&mut self, path: &RepoPath) -> ChangeResult<Found> {
        self.worktree.check_name(path, Mode::FILE)?;
        let entry = staged_entry(self.index, path.as_bstr());
        let metadata = match self.worktree.occupant(path)? {
            Occupant::Entry(metadata) => metadata,
            Occupant::Directory => return self.read_directory(path),
            Occupant::Nothing | Occupant::BehindObstacle(_) => {
                return Ok(match entry {
                    Some(entry) if is_skipped(entry) => Found::AsStaged,
                    _ => Found::Nothing,
                });
            }
        };
        let ours = self
            .index
            .entry_by_path_and_stage(path.as_bstr(), Stage::Ours);
        let file = FileOnDisk {
            metadata: &metadata,
            tracked: entry.or(ours).map(|entry| entry.mode),
            index: self.index,
        };
        let content = self
            .filters
            .content_of_file(&self.worktree, path, file, Blob::Store)?
            .ok_or_else(|| ChangeError::Untrackable(path.clone()))?;
        Ok(Found::Content(content, Stat::from_fs(&metadata).ok()))
    }

    /// A directory counts if it is a repository, and otherwise only says that no file
    /// is there.
    fn read_directory(&self, path: &RepoPath) -> ChangeResult<Found> {
        let untrackable = || ChangeError::Untrackable(path.clone());
        if self.worktree.is_repository(path)? {
            let submodule = gix::open(self.worktree.absolute(path))?;
            let commit = submodule.head_id().map_err(|_| untrackable())?;
            let content = Content {
                mode: Mode::COMMIT,
                id: commit.detach(),
            };
            return Ok(Found::Content(content, None));
        }
        match staged_entry(self.index, path.as_bstr()) {
            Some(entry) if entry.mode == Mode::COMMIT => Ok(Found::AsStaged),
            _ if self.index.entry_range(path.as_bstr()).is_some() => Ok(Found::Nothing),
            _ => Err(untrackable()),
        }
    }
}

#[cfg(test)]
mod tests;
