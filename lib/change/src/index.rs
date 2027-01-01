//! The index, held locked from the moment it is read until it is replaced, so
//! that no change of another program is lost in between.

use crate::{
    ChangeError, ChangeResult,
    content::{Content, Staged, lasting_flags},
    inspect::{FileState, Inspector},
    worktree::Worktree,
};
use bstr::BStr;
use gitgrs_git::{RepoPath, TreeId};
use gitgrs_host::IoCopy;
use gix::{
    index::{
        Entry, File, State,
        entry::{Flags, Mode, Stage, Stat},
        file::init::OpenError,
        write,
    },
    lock::{self, acquire::Fail},
};
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
};

pub(crate) struct LockedIndex {
    lock: lock::File,
    file: File,
    /// Whether there was an index file. A clone that checked nothing out has none.
    is_born: bool,
    skip_hash: bool,
    /// The paths whose stat data was recorded since the index was read.
    recorded: HashSet<RepoPath>,
}

/// The index file, or an empty index where there is none.
fn read(repository: &gix::Repository) -> ChangeResult<(File, bool)> {
    let index = match repository.open_index() {
        Ok(file) => (file, true),
        Err(error) => {
            let is_missing = error
                .downcast_any_ref::<OpenError>()
                .is_some_and(|open| open.source.kind() == io::ErrorKind::NotFound);
            if !is_missing {
                return Err(error.into());
            }
            let empty = State::new(repository.object_hash());
            (File::from_state(empty, repository.index_path()), false)
        }
    };
    if index.0.is_sparse() {
        return Err(ChangeError::SparseIndex);
    }
    Ok(index)
}

/// The index as another program last wrote it, for an operation that changes
/// nothing in it.
pub(crate) fn snapshot(repository: &gix::Repository) -> ChangeResult<File> {
    read(repository).map(|(file, _)| file)
}

impl LockedIndex {
    pub(crate) fn acquire(repository: &gix::Repository) -> ChangeResult<Self> {
        let path = repository.index_path();
        let lock = lock::File::acquire(
            &path,
            Fail::Immediately,
            None,
            repository.refs.shared_repository_permissions,
            None,
        )
        .map_err(|error| {
            let is_held = error
                .iter_errors()
                .filter_map(|cause| cause.downcast_ref::<io::Error>())
                .any(|cause| cause.kind() == io::ErrorKind::AlreadyExists);
            if is_held || error.is_conflict() {
                let mut lock = path.clone().into_os_string();
                lock.push(".lock");
                ChangeError::IndexLocked(lock.into())
            } else {
                error.into()
            }
        })?;
        let (file, is_born) = read(repository)?;
        Ok(Self {
            lock,
            file,
            is_born,
            skip_hash: repository
                .config_snapshot()
                .boolean("index.skipHash")
                .unwrap_or_default(),
            recorded: HashSet::new(),
        })
    }

    pub(crate) fn state(&self) -> &State {
        &self.file
    }

    pub(crate) fn is_born(&self) -> bool {
        self.is_born
    }

    /// Make the index hold `after` at every path that it names.
    pub(crate) fn stage(&mut self, after: &BTreeMap<RepoPath, Staged>) {
        let mut missing = Vec::new();
        for (path, staged) in after {
            let flags = self.lasting_flags(path);
            let is_updated = match staged {
                Staged::Content(content) => self.update_in_place(path, *content),
                _ => false,
            };
            if !is_updated {
                missing.extend(
                    staged
                        .entries()
                        .into_iter()
                        .map(|entry| (path, flags, entry)),
                );
            }
        }
        self.file.remove_entries(|_, path, entry| {
            let Some(staged) = after.get(&RepoPath::from(path)) else {
                return false;
            };
            let is_wanted = entry.stage() == Stage::Unconflicted
                && matches!(staged, Staged::Content(content) if *content == Content::from(&*entry));
            !is_wanted
        });
        for (path, flags, (stage, content)) in missing {
            self.file.dangerously_push_entry(
                Stat::default(),
                content.id,
                flags | Flags::from_stage(stage),
                content.mode,
                path.as_bstr(),
            );
        }
        self.file.sort_entries();
    }

    fn lasting_flags(&self, path: &RepoPath) -> Flags {
        let entry = self
            .file
            .entry_by_path_and_stage(path.as_bstr(), Stage::Unconflicted);
        let flags = entry.map(|entry| lasting_flags(entry.flags));
        match flags.unwrap_or(Flags::empty()) {
            flags if flags.contains(Flags::SKIP_WORKTREE) => flags | Flags::EXTENDED,
            flags => flags,
        }
    }

    fn update_in_place(&mut self, path: &RepoPath, content: Content) -> bool {
        let Some(entry) = self
            .file
            .entry_mut_by_path_and_stage(path.as_bstr(), Stage::Unconflicted)
        else {
            return false;
        };
        let is_unfinished = entry.flags.contains(Flags::INTENT_TO_ADD);
        if Content::from(&*entry) != content || is_unfinished {
            entry.id = content.id;
            entry.mode = content.mode;
            entry.stat = Stat::default();
            entry.flags.remove(Flags::INTENT_TO_ADD);
            if !entry.flags.contains(Flags::SKIP_WORKTREE) {
                entry.flags.remove(Flags::EXTENDED);
            }
        }
        true
    }

    /// Record that the file at `path` holds what the index does, so that git need
    /// not read it again to find out.
    pub(crate) fn record_stat(&mut self, path: &RepoPath, stat: Stat) {
        if let Some(entry) = self
            .file
            .entry_mut_by_path_and_stage(path.as_bstr(), Stage::Unconflicted)
        {
            entry.stat = stat;
            self.recorded.insert(path.clone());
        }
    }

    /// Record the stat data of those files that hold what the index does.
    pub(crate) fn refresh<'path>(
        &mut self,
        repository: &gix::Repository,
        paths: impl IntoIterator<Item = &'path RepoPath>,
    ) -> ChangeResult<()> {
        let worktree = Worktree::of(repository)?;
        let mut inspector = Inspector::new(repository, &worktree, &self.file)?;
        let mut stats = Vec::new();
        for path in paths {
            if let Some(entry) = staged_entry(&self.file, path.as_bstr())
                && let FileState::Unchanged(stat) = inspector.file_state(path, entry, &self.file)?
            {
                stats.push((path, stat));
            }
        }
        for (path, stat) in stats {
            self.record_stat(path, stat);
        }
        Ok(())
    }

    /// Mark a path as left out of the working directory.
    pub(crate) fn skip_worktree(&mut self, path: &RepoPath) {
        if let Some(entry) = self
            .file
            .entry_mut_by_path_and_stage(path.as_bstr(), Stage::Unconflicted)
        {
            entry.flags.insert(Flags::SKIP_WORKTREE | Flags::EXTENDED);
        }
    }

    /// Forget when the file at `path` was last known to hold what the index does.
    pub(crate) fn distrust_stat(&mut self, path: &RepoPath) {
        if let Some(entry) = self
            .file
            .entry_mut_by_path_and_stage(path.as_bstr(), Stage::Unconflicted)
        {
            entry.stat.size = 0;
        }
    }

    /// A file that was written in the same instant as the old index can have
    /// changed since without a trace in its stat data. The new index is younger
    /// and would hide that, so such an entry loses its stat data.
    fn expose_racy_changes(&mut self, repository: &gix::Repository) -> ChangeResult<()> {
        let options = repository.stat_options()?;
        let suspects: Vec<RepoPath> = self
            .file
            .entries()
            .iter()
            .filter(|entry| entry.stage() == Stage::Unconflicted)
            .filter(|entry| !entry.mode.is_submodule())
            .filter(|entry| entry.stat.is_racy(self.file.timestamp(), options))
            .map(|entry| RepoPath::from(entry.path(&self.file)))
            .filter(|path| !self.recorded.contains(path))
            .collect();
        if suspects.is_empty() {
            return Ok(());
        }
        let worktree = Worktree::of(repository)?;
        let mut inspector = Inspector::new(repository, &worktree, &self.file)?;
        let mut changed = Vec::new();
        for path in suspects {
            if let Some(entry) = staged_entry(&self.file, path.as_bstr())
                && inspector.is_racily_changed(&path, entry, &self.file)?
            {
                changed.push(path);
            }
        }
        for path in changed {
            self.distrust_stat(&path);
        }
        Ok(())
    }

    /// Replace the index file, unless an error gives the lock up.
    pub(crate) fn commit<Sys: IoCopy>(self, repository: &gix::Repository) -> ChangeResult<()> {
        self.commit_after::<Sys>(repository, || Ok(()))
    }

    /// Do `last_step`, and then replace the index file. Neither happens if the step fails
    /// or there is no room for the new index, because that is written first.
    pub(crate) fn commit_after<Sys: IoCopy>(
        mut self,
        repository: &gix::Repository,
        last_step: impl FnOnce() -> ChangeResult<()>,
    ) -> ChangeResult<()> {
        self.expose_racy_changes(repository)?;
        let path = self.file.path().to_owned();
        let options = write::Options {
            extensions: write::Extensions::All,
            skip_hash: self.skip_hash,
        };
        let mut bytes = Vec::new();
        self.file.write_to(&mut bytes, options)?;
        Sys::copy(&mut bytes.as_slice(), &mut self.lock).map_err(ChangeError::file(&path))?;
        // Somebody can have deleted the lock by hand.
        let lock_path = self.lock.lock_path();
        fs::symlink_metadata(lock_path).map_err(ChangeError::file(lock_path))?;
        last_step()?;
        self.lock
            .commit()
            .map_err(|error| ChangeError::file(&path)(error.error))?;
        Ok(())
    }
}

/// The paths that have conflicts, each one once.
pub(crate) fn unresolved_paths(state: &State) -> Vec<RepoPath> {
    let mut paths: Vec<RepoPath> = state
        .entries()
        .iter()
        .filter(|entry| entry.stage() != Stage::Unconflicted)
        .map(|entry| RepoPath::from(entry.path(state)))
        .collect();
    paths.dedup();
    paths
}

pub(crate) fn refuse_unresolved(state: &State) -> ChangeResult<()> {
    match unresolved_paths(state) {
        paths if paths.is_empty() => Ok(()),
        paths => Err(ChangeError::Unresolved(paths)),
    }
}

/// Every path where the index is not what the tree holds, with what that is. A path
/// with a conflict is always among them.
pub(crate) fn differences(
    repository: &gix::Repository,
    tree: TreeId,
    index: &State,
) -> ChangeResult<BTreeMap<RepoPath, Option<Content>>> {
    let committed = repository.index_from_tree(&tree.object_id())?;
    let holds = |entry: &Entry| (entry.stage(), Content::from(entry));
    let mut differences = BTreeMap::new();
    for entry in index.entries() {
        let path = entry.path(index);
        let expected = staged_entry(&committed, path);
        if expected.map(holds) != Some(holds(entry)) {
            differences.insert(path.into(), expected.map(Content::from));
        }
    }
    for entry in committed.entries() {
        let path = entry.path(&committed);
        if index.entry_range(path).is_none() {
            differences.insert(path.into(), Some(entry.into()));
        }
    }
    Ok(differences)
}

pub(crate) fn refuse_staged_changes(
    repository: &gix::Repository,
    tree: TreeId,
    index: &State,
) -> ChangeResult<()> {
    let changes = differences(repository, tree, index)?;
    if changes.is_empty() {
        Ok(())
    } else {
        Err(ChangeError::StagedChanges(changes.into_keys().collect()))
    }
}

/// What the index holds at a path that has no conflict.
pub(crate) fn staged_entry<'state>(state: &'state State, path: &BStr) -> Option<&'state Entry> {
    state.entry_by_path_and_stage(path, Stage::Unconflicted)
}

/// The entries below a directory.
pub(crate) fn entries_below<'state>(state: &'state State, directory: &RepoPath) -> &'state [Entry] {
    let mut prefix = directory.as_bstr().to_owned();
    prefix.push(b'/');
    state.prefixed_entries(prefix.as_ref()).unwrap_or_default()
}

/// Whether the entry is marked as one whose file the working directory leaves out.
pub(crate) fn is_skipped(entry: &Entry) -> bool {
    entry.flags.contains(Flags::SKIP_WORKTREE)
}

pub(crate) fn is_file_mode(mode: Mode) -> bool {
    mode == Mode::FILE || mode == Mode::FILE_EXECUTABLE
}
