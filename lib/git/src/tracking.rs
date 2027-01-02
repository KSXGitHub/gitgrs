use crate::{BranchName, RefName, RemoteName};
use bstr::BString;
use derive_more::{Display, Error};
use gix::{
    refspec::{
        MatchGroup, RefSpec,
        match_group::{Item, SourceRef},
    },
    remote::Direction,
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
    fn read(local: &gix::Repository, name: RemoteName) -> Self {
        let remote = local.try_find_remote(name.as_bstr());
        let remote = remote.and_then(Result::ok);
        let refspecs = remote.map(|remote| remote.refspecs(Direction::Fetch).to_vec());
        Self {
            name,
            refspecs: refspecs.unwrap_or_default(),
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

fn whole_name(name: BString) -> Origin {
    let is_whole = name.starts_with(b"refs/");
    is_whole.then(|| RefName::new(name).ok()).flatten()
}

impl Tracking {
    pub(crate) fn read(local: &gix::Repository, remotes: &[RemoteName]) -> Self {
        let remotes = remotes.iter().cloned();
        Self(remotes.map(|name| Remote::read(local, name)).collect())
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
        let Self(remotes) = self;
        let mut remotes = remotes.iter();
        let remote = remotes.find(|known| known.name == *remote);
        let origins = remote.map(|remote| remote.origins(fetched));
        let origins = origins.into_iter().flatten().flatten();
        origins.filter_map(|name| name.branch()).collect()
    }
}
