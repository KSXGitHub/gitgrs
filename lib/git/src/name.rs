use bstr::{BStr, BString, ByteSlice};
use derive_more::{Display, Error};
use gitgrs_text::spell_controls;
use gix::refs::{FullName, FullNameRef};
use pipe_trait::Pipe;
use std::{ffi::OsStr, fmt, os::unix::ffi::OsStrExt, path::Path};

const BRANCH_PREFIX: &str = "refs/heads/";
const REMOTE_PREFIX: &str = "refs/remotes/";
const TAG_PREFIX: &str = "refs/tags/";
const STASH: &str = "refs/stash";

/// What a ref is, by where its name puts it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum RefKind {
    Branch,
    RemoteBranch,
    Tag,
    Stash,
    Other,
}

/// A full name, such as `refs/heads/main` or `HEAD`.
#[derive(Clone, Debug, Display, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[display("{}", _0.as_bstr())]
pub struct RefName(FullName);

/// A name that git's rules reject.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
#[display("“{_0}” is not a valid name")]
pub struct InvalidName(#[error(not(source))] pub(crate) BString);

impl RefName {
    pub fn new(name: impl Into<BString>) -> Result<Self, InvalidName> {
        let name = name.into();
        name.clone()
            .pipe(FullName::try_from)
            .map(Self)
            .map_err(|_| InvalidName(name))
    }

    #[must_use]
    pub fn kind(&self) -> RefKind {
        let name = self.as_bstr();
        if name.starts_with_str(BRANCH_PREFIX) {
            RefKind::Branch
        } else if name.starts_with_str(REMOTE_PREFIX) {
            RefKind::RemoteBranch
        } else if name.starts_with_str(TAG_PREFIX) {
            RefKind::Tag
        } else if name == STASH {
            RefKind::Stash
        } else {
            RefKind::Other
        }
    }

    /// The name without the prefix that its [`RefKind`] implies. The name of a
    /// [`RefKind::Other`] has no such prefix and stays whole.
    #[must_use]
    pub fn short(&self) -> &BStr {
        let name = self.as_bstr();
        [BRANCH_PREFIX, REMOTE_PREFIX, TAG_PREFIX]
            .into_iter()
            .find_map(|prefix| name.strip_prefix(prefix.as_bytes()))
            .map(ByteSlice::as_bstr)
            .unwrap_or(name)
    }

    #[must_use]
    pub fn as_bstr(&self) -> &BStr {
        self.0.as_bstr()
    }

    #[must_use]
    pub fn full_name(&self) -> &FullNameRef {
        self.0.as_ref()
    }

    /// The branch this names, if it names one.
    #[must_use]
    pub fn branch(&self) -> Option<BranchName> {
        (self.kind() == RefKind::Branch).then(|| BranchName(self.short().to_owned()))
    }

    /// The tag this names, if it names one.
    #[must_use]
    pub fn tag(&self) -> Option<TagName> {
        (self.kind() == RefKind::Tag).then(|| TagName(self.short().to_owned()))
    }
}

impl From<FullName> for RefName {
    fn from(name: FullName) -> Self {
        Self(name)
    }
}

impl From<&FullNameRef> for RefName {
    fn from(name: &FullNameRef) -> Self {
        Self(name.to_owned())
    }
}

impl From<RefName> for FullName {
    fn from(name: RefName) -> Self {
        name.0
    }
}

macro_rules! short_name {
    ($(#[$meta:meta])* $name:ident in $prefix:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Display, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $name(BString);

        impl $name {
            pub fn new(name: impl Into<BString>) -> Result<Self, InvalidName> {
                let name = name.into();
                let is_option_like = name.starts_with(b"-");
                if is_option_like || full_name($prefix, &name).is_err() {
                    return Err(InvalidName(name));
                }
                Ok(Self(name))
            }

            #[must_use]
            pub fn as_bstr(&self) -> &BStr {
                self.0.as_bstr()
            }

            pub fn ref_name(&self) -> Result<RefName, InvalidName> {
                full_name($prefix, &self.0)
            }
        }
    };
}

fn full_name(prefix: &str, short: &BString) -> Result<RefName, InvalidName> {
    let mut name = BString::from(prefix);
    name.extend_from_slice(short);
    RefName::new(name)
}

short_name!(
    /// A local branch, without `refs/heads/`.
    BranchName in BRANCH_PREFIX
);
short_name!(
    /// A tag, without `refs/tags/`.
    TagName in TAG_PREFIX
);
short_name!(
    /// A configured remote, such as `origin`.
    RemoteName in REMOTE_PREFIX
);

impl RemoteName {
    /// The name that `branch` of this remote has here, such as `refs/remotes/origin/main`.
    pub fn tracking_ref(&self, branch: &BranchName) -> Result<RefName, InvalidName> {
        let mut short = self.0.clone();
        short.push(b'/');
        short.extend_from_slice(branch.as_bstr());
        full_name(REMOTE_PREFIX, &short)
    }

    /// The remote's branch that `tracking` follows, if it is one of this remote's.
    #[must_use]
    pub fn tracked_branch(&self, tracking: &RefName) -> Option<BranchName> {
        (tracking.kind() == RefKind::RemoteBranch)
            .then(|| tracking.short().strip_prefix(self.0.as_slice()))
            .flatten()
            .and_then(|rest| rest.strip_prefix(b"/"))
            .filter(|branch| !branch.is_empty())
            .map(BString::from)
            .map(BranchName)
    }
}

/// A path inside a repository: bytes, relative to its root, separated by `/`.
///
/// It is displayed on one line, with its control characters spelled out.
#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RepoPath(BString);

impl RepoPath {
    #[must_use]
    pub fn as_bstr(&self) -> &BStr {
        self.0.as_bstr()
    }

    #[must_use]
    pub fn file_name(&self) -> &BStr {
        self.0
            .rsplit_once_str("/")
            .map(|(_, name)| name.as_bstr())
            .unwrap_or(self.as_bstr())
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        Path::new(OsStr::from_bytes(&self.0))
    }
}

impl fmt::Display for RepoPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&spell_controls(&self.0.to_str_lossy()))
    }
}

impl<Bytes: Into<BString>> From<Bytes> for RepoPath {
    fn from(path: Bytes) -> Self {
        Self(path.into())
    }
}

#[cfg(test)]
mod tests;
