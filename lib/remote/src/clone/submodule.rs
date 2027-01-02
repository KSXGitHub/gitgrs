use super::{
    SubmoduleFailure, checkout, create_repository, destination::Destination, file_error, head,
    receive::Source,
};
use crate::{
    RemoteError, RemoteResult, RemoteUrl, Session,
    config::{self, Setting},
    transport::ChosenBy,
};
use gix::{
    ObjectId, Repository,
    bstr::{BString, ByteSlice},
    create,
    refs::{
        FullName, Target,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
    submodule::config::Update,
};
use std::{
    ffi::OsStr,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};

/// Clone the submodules of a repository that was just checked out, and theirs.
/// Nothing but a cancellation ends this early.
pub(super) fn clone_all(
    parent: &Repository,
    parent_url: &RemoteUrl,
    session: &Session,
    failures: &mut Vec<SubmoduleFailure>,
) -> RemoteResult<()> {
    let Some(submodules) = parent.submodules()? else {
        return Ok(());
    };
    for submodule in submodules {
        session.check_cancelled()?;
        let path = submodule
            .path()
            .unwrap_or_else(|_| submodule.name().to_owned());
        let mut below = Vec::new();
        let pending = Pending {
            parent,
            parent_url,
            submodule,
        };
        match pending.clone(session, &mut below) {
            Err(RemoteError::Cancelled) => return Err(RemoteError::Cancelled),
            Err(error) => failures.push(SubmoduleFailure { path, error }),
            Ok(()) => failures.extend(below.into_iter().map(|failure| {
                SubmoduleFailure {
                    path: [path.as_bytes(), failure.path.as_bytes()]
                        .join(&b'/')
                        .into(),
                    ..failure
                }
            })),
        }
    }
    Ok(())
}

/// A submodule that has nothing but an entry in the index of its parent.
struct Pending<'a> {
    parent: &'a Repository,
    parent_url: &'a RemoteUrl,
    submodule: gix::Submodule<'a>,
}

impl Pending<'_> {
    fn clone(&self, session: &Session, failures: &mut Vec<SubmoduleFailure>) -> RemoteResult<()> {
        let Some(commit) = self.submodule.index_id()? else {
            return Ok(());
        };
        if self.submodule.update()? == Some(Update::None) {
            return Ok(());
        }
        let url = self
            .parent_url
            .join(self.submodule.url()?.to_bstring().as_bstr())?;
        let Some(work_dir) = self.work_dir()? else {
            return Ok(());
        };
        let work_dir = Destination::claim(&work_dir)?;
        let git_dir = Destination::claim(&self.git_dir()?)?;
        let mut repository = create_repository(git_dir.path(), create::Kind::Bare)?;
        join_directories(&mut repository, work_dir.path())?;
        let source = Source {
            url: &url,
            chosen_by: ChosenBy::Repository,
            bare: false,
        };
        let ref_map = source.receive(&mut repository, session)?;
        head::follow_remote(&mut repository, &ref_map, &source)?;
        if !repository.has_object(commit) {
            source.receive_commit(&repository, commit, session)?;
        }
        detach_head(&repository, commit)?;
        checkout::check_out_head(&repository, session)?;
        self.register(&url)?;
        clone_all(&repository, &url, session, failures)?;
        git_dir.keep();
        work_dir.keep();
        Ok(())
    }

    /// Where the files of the submodule go. A path that leaves the working
    /// directory of the parent, or that leads through a symbolic link, is an error.
    fn work_dir(&self) -> RemoteResult<Option<PathBuf>> {
        let Some(parent) = self.parent.workdir() else {
            return Ok(None);
        };
        let path = gix::path::from_bstring(self.submodule.path()?)?;
        let mut work_dir = parent.to_owned();
        for component in path.components() {
            work_dir.push(component);
            let is_plain = matches!(component, Component::Normal(name) if !is_git_dir(name));
            let is_link = work_dir.is_symlink();
            if !is_plain || is_link {
                return Err(RemoteError::ForbiddenSubmodulePath { path: path.clone() });
            }
        }
        Ok(Some(work_dir))
    }

    /// Where the git directory of the submodule goes. One within that of another
    /// submodule is an error, because its files could be taken for hooks or refs.
    fn git_dir(&self) -> RemoteResult<PathBuf> {
        let git_dir = self.submodule.git_dir()?;
        let modules = self.parent.common_dir().join("modules");
        let is_nested = git_dir
            .ancestors()
            .skip(1)
            .take_while(|above| *above != modules)
            .map(|above| above.join("HEAD"))
            .any(|head| head.exists());
        if is_nested {
            return Err(RemoteError::ForbiddenSubmodulePath { path: git_dir });
        }
        Ok(git_dir)
    }

    /// Note in the configuration of the parent that the submodule is in use.
    fn register(&self, url: &RemoteUrl) -> RemoteResult<()> {
        let setting = |key, value| Setting {
            section: "submodule",
            subsection: Some(self.submodule.name()),
            key,
            value,
        };
        let settings = [
            setting("active", "true".into()),
            setting("url", url.without_password()),
        ];
        config::write(&mut self.parent.clone(), settings)
    }
}

fn is_git_dir(name: &OsStr) -> bool {
    name.eq_ignore_ascii_case(".git")
}

/// Tell the git directory and the working directory of a submodule where the
/// other one is.
fn join_directories(repository: &mut Repository, work_dir: &Path) -> RemoteResult<()> {
    let git_dir = repository.git_dir().to_owned();
    let link = work_dir.join(".git");
    let mut content = BString::from("gitdir: ");
    content.extend_from_slice(path_bytes(&relative_path(work_dir, &git_dir)));
    content.push(b'\n');
    fs::write(&link, content).map_err(file_error(&link))?;
    let setting = |key, value| Setting {
        section: "core",
        subsection: None,
        key,
        value,
    };
    let work_dir = relative_path(&git_dir, work_dir);
    let settings = [
        setting("bare", "false".into()),
        // The repository was made as a bare one, which keeps no logs.
        setting("logAllRefUpdates", "true".into()),
        setting("worktree", path_bytes(&work_dir).into()),
    ];
    config::write(repository, settings)
}

fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

/// How to get from one directory to another one, where both paths are absolute.
fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let common = from
        .components()
        .zip(to.components())
        .take_while(|(from, to)| from == to)
        .count();
    from.components()
        .skip(common)
        .map(|_| Component::ParentDir)
        .chain(to.components().skip(common))
        .collect()
}

fn detach_head(repository: &Repository, commit: ObjectId) -> RemoteResult<()> {
    repository.edit_reference(RefEdit {
        change: Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: format!("checkout: moving to {commit}").into(),
            },
            expected: PreviousValue::Any,
            new: Target::Object(commit),
        },
        name: FullName::try_from("HEAD").map_err(gix::Error::from_error)?,
        deref: false,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests;
