use crate::{BranchName, RefName, RemoteName};
use bstr::{BString, ByteSlice};
use derive_more::{Display, Error};
use gix::{
    config::file::Metadata,
    refspec::{
        MatchGroup, RefSpec,
        match_group::{Item, SourceRef},
        parse::Operation,
    },
    remote::Direction,
    sec::Trust,
};

#[cfg(test)]
mod tests;

/// A ref as a remote has it.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
#[display("{name} of {remote}")]
pub struct RemoteRef {
    pub remote: RemoteName,
    pub name: RefName,
}

/// What the configuration says that a branch follows.
pub(crate) struct Followed {
    /// A remote, or `.` for this repository.
    remote: BString,
    name: RefName,
}

impl Followed {
    /// Nothing if it is not a ref of a remote that has a name.
    pub(crate) fn on_remote(self) -> Option<RemoteRef> {
        Some(RemoteRef {
            remote: RemoteName::new(self.remote).ok()?,
            name: self.name,
        })
    }
}

pub(crate) fn followed(local: &gix::Repository, branch: &BranchName) -> Option<Followed> {
    let remote = local.branch_remote_name(branch.as_bstr(), Direction::Fetch)?;
    let branch = branch.ref_name().ok()?;
    let name = local.branch_remote_ref_name(branch.full_name(), Direction::Fetch)?;
    Some(Followed {
        remote: remote.as_bstr().to_owned(),
        name: name.ok()?.into(),
    })
}

/// The configured remotes, in the order of the names.
pub(crate) fn remote_names(local: &gix::Repository) -> Vec<RemoteName> {
    let names = local.remote_names();
    let names = names.into_iter().map(RemoteName::new);
    names.filter_map(Result::ok).collect()
}

/// Why it is not known which ref of a remote is fetched to a ref here.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
pub enum UnknownOrigin {
    #[display("no remote is configured to fetch {_0}")]
    #[error(ignore)]
    Untracked(RefName),
    /// What `main` means in a refspec such as `main:refs/remotes/origin/main` depends on the
    /// refs that the remote has.
    #[display("the refspec that fetches {_0} does not spell out the name of the ref on the remote")]
    #[error(ignore)]
    Abbreviated(RefName),
    #[display("several refs are fetched to {fetched}: {}", list(origins))]
    Ambiguous {
        fetched: RefName,
        origins: Vec<RemoteRef>,
    },
}

fn list(origins: &[RemoteRef]) -> String {
    let origins: Vec<_> = origins.iter().map(ToString::to_string).collect();
    origins.join(", ")
}

/// Where the refs here are fetched from, as the fetch refspecs of the remotes say.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Tracking(Vec<Remote>);

#[derive(Clone, Debug, Eq, PartialEq)]
struct Remote {
    name: RemoteName,
    refspecs: Vec<RefSpec>,
}

/// What a refspec calls the ref of the remote. Nothing for a name that is not whole.
type Origin = Option<RefName>;

impl Remote {
    /// Read only the refspecs. The library knows no remote with a URL that it cannot read, and git
    /// reads more of them.
    fn read(local: &gix::Repository, name: RemoteName) -> Self {
        let config = local.config_snapshot();
        let is_trusted = |meta: &Metadata| meta.trust == Trust::Full;
        let refspecs = config.plumbing().raw_values_filter_by(
            "remote",
            Some(name.as_bstr()),
            "fetch",
            is_trusted,
        );
        let refspecs = refspecs.unwrap_or_default();
        let refspecs = refspecs.iter().filter_map(|refspec| {
            let refspec = gix::refspec::parse(refspec.as_bstr(), Operation::Fetch);
            Some(refspec.ok()?.to_owned())
        });
        Self {
            refspecs: refspecs.collect(),
            name,
        }
    }

    fn origins<'name>(&self, fetched: impl Iterator<Item = &'name RefName> + Clone) -> Vec<Origin> {
        let items = fetched.map(|name| Item {
            full_ref_name: name.as_bstr(),
            target: None,
            object: None,
        });
        let refspecs = self.refspecs.iter().map(RefSpec::to_ref);
        let matched = MatchGroup::from_fetch_specs(refspecs).match_rhs(items);
        let names = matched
            .mappings
            .into_iter()
            .map(|mapping| match mapping.lhs {
                SourceRef::FullName(name) => name.into_owned(),
                SourceRef::ObjectId(id) => id.to_string().into(),
            });
        names.map(whole_name).collect()
    }
}

impl Remote {
    /// Where a ref of the remote is fetched to.
    fn fetched(&self, name: &RefName) -> Option<RefName> {
        let item = Item {
            full_ref_name: name.as_bstr(),
            target: None,
            object: None,
        };
        let refspecs = self.refspecs.iter().map(RefSpec::to_ref);
        let matched = MatchGroup::from_fetch_specs(refspecs).match_lhs([item].into_iter());
        let mut fetched = matched.mappings.into_iter().filter_map(|found| found.rhs);
        RefName::new(fetched.next()?.into_owned()).ok()
    }
}

fn whole_name(name: BString) -> Origin {
    let is_whole = name.starts_with(b"refs/");
    is_whole.then(|| RefName::new(name).ok()).flatten()
}

impl Tracking {
    /// What the configuration says.
    #[must_use]
    pub fn of(local: &gix::Repository) -> Self {
        let remotes = remote_names(local).into_iter();
        Self(remotes.map(|name| Remote::read(local, name)).collect())
    }

    fn remote(&self, name: &RemoteName) -> Option<&Remote> {
        let Self(remotes) = self;
        remotes.iter().find(|remote| remote.name == *name)
    }

    /// The ref here that a ref of a remote is fetched to.
    fn fetched(&self, origin: &RemoteRef) -> Option<RefName> {
        self.remote(&origin.remote)?.fetched(&origin.name)
    }

    /// The ref here that the configuration says a branch follows, which may be another branch and
    /// need not exist.
    #[must_use]
    pub fn upstream(&self, local: &gix::Repository, branch: &BranchName) -> Option<RefName> {
        let followed = followed(local, branch)?;
        if followed.remote == "." {
            return Some(followed.name);
        }
        self.fetched(&followed.on_remote()?)
    }

    /// The ref of a remote that is fetched to a ref here.
    ///
    /// # Errors
    ///
    /// If there is none, or if it is not certain which one it is.
    pub fn origin(&self, fetched: &RefName) -> Result<RemoteRef, UnknownOrigin> {
        let Self(remotes) = self;
        let mut origins = Vec::new();
        for remote in remotes {
            for origin in remote.origins([fetched].into_iter()) {
                let name = origin.ok_or_else(|| UnknownOrigin::Abbreviated(fetched.clone()))?;
                let remote = remote.name.clone();
                origins.push(RemoteRef { remote, name });
            }
        }
        match origins.as_slice() {
            [] => Err(UnknownOrigin::Untracked(fetched.clone())),
            [origin] => Ok(origin.clone()),
            _ => Err(UnknownOrigin::Ambiguous {
                fetched: fetched.clone(),
                origins,
            }),
        }
    }

    /// The branches of a remote that are fetched to some of these refs, as the remote calls
    /// them.
    pub fn branches<'name>(
        &self,
        remote: &RemoteName,
        fetched: impl Iterator<Item = &'name RefName> + Clone,
    ) -> Vec<BranchName> {
        let origins = self.remote(remote).map(|remote| remote.origins(fetched));
        let origins = origins.into_iter().flatten().flatten();
        origins.filter_map(|name| name.branch()).collect()
    }
}
