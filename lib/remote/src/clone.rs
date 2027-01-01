use crate::{RemoteError, RemoteResult, RemoteUrl, Session, local, transport::ChosenBy};
use destination::Destination;
use gitgrs_git::Repository;
use gix::{bstr::BString, create, url::Scheme};
use receive::Source;
use std::{io, path::Path};

mod checkout;
mod destination;
mod head;
mod receive;
mod submodule;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CloneOptions {
    /// Make a repository without a working directory, whose branches are those of
    /// the remote.
    pub bare: bool,
}

/// What a clone made.
#[derive(Debug)]
pub struct CloneReport {
    pub repository: Repository,
    /// The submodules that could not be cloned, which does not make the clone
    /// itself fail.
    pub submodule_failures: Vec<SubmoduleFailure>,
}

#[derive(Debug)]
pub struct SubmoduleFailure {
    /// Where the submodule is, seen from the top of the clone.
    pub path: BString,
    pub error: RemoteError,
}

/// Clone the repository at `url` into `destination`, which must be empty or not
/// exist, and check out the branch that the remote has checked out.
///
/// On a failure, everything that this created is removed. A password in `url` is
/// not written to the configuration of the clone.
pub fn clone(
    url: &RemoteUrl,
    destination: &Path,
    options: CloneOptions,
    session: &Session,
) -> RemoteResult<CloneReport> {
    let session = &session.for_operation();
    session.check_cancelled()?;
    let url = url.absolute(&session.environment)?;
    let destination = Destination::claim(destination)?;
    if *url.scheme() == Scheme::File {
        // Once the new repository is there, a URL of the same place would lead to it.
        local::open(&url)?;
    }
    let kind = if options.bare {
        create::Kind::Bare
    } else {
        create::Kind::WithWorktree
    };
    let mut repository = create_repository(destination.path(), kind)?;
    let source = Source {
        url: &url,
        chosen_by: ChosenBy::User,
        bare: options.bare,
    };
    let ref_map = source.receive(&mut repository, session)?;
    head::follow_remote(&mut repository, &ref_map, &source)?;
    let mut submodule_failures = Vec::new();
    if !options.bare {
        checkout::check_out_head(&repository, session)?;
        submodule::clone_all(&repository, &url, session, &mut submodule_failures)?;
    }
    let repository = Repository::open(destination.path())?;
    destination.keep();
    Ok(CloneReport {
        repository,
        submodule_failures,
    })
}

fn create_repository(path: &Path, kind: create::Kind) -> RemoteResult<gix::Repository> {
    let created = create::into(path, kind, create::Options::default())?;
    Ok(gix::open(created.as_ref())?)
}

fn file_error(path: &Path) -> impl FnOnce(io::Error) -> RemoteError {
    |source| RemoteError::File {
        path: path.to_owned(),
        source,
    }
}
