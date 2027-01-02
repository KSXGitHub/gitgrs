pub(crate) mod links;

use crate::{
    notice::{Notice, Severity},
    user::User,
};
use bstr::{BStr, BString, ByteSlice};
use gitgrs_custom_action::CustomActions;
use gitgrs_git::{
    CommitId, GitResult, Head, Ref, RefKind, RefName, RefSnapshot, RemoteName, RemoteRef,
    Repository, Timestamp,
};
use gitgrs_text::{ZonedDateTime, spell_controls};
use links::MessageLinks;
use std::{path::Path, sync::Arc};

/// A repository as it was when it was last read.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(crate) repository: Repository,
    pub(crate) snapshot: Arc<RefSnapshot>,
    pub(crate) settings: RepositorySettings,
}

/// What the configuration of the repository tells this program.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct RepositorySettings {
    /// The one that the user has made the main one.
    pub(crate) main_remote: Option<RemoteName>,
    /// The refs whose history stays in the first lanes.
    pub(crate) mainline: Vec<RefName>,
    pub(crate) links: MessageLinks,
    pub(crate) actions: CustomActions,
    pub(crate) filter: KeptFilter,
}

/// The filter of the history that the repository was left with.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct KeptFilter {
    pub(crate) is_kept: bool,
    pub(crate) paths: BString,
    pub(crate) only_labelled: bool,
}

/// What the header bar says about the repository.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Heading {
    /// The name and the folder it is in.
    pub(crate) title: String,
    pub(crate) branch: String,
    /// What the window system calls the window.
    pub(crate) window: String,
}

/// The current time, in seconds since 1970.
pub(crate) fn now() -> i64 {
    Timestamp::now(0).seconds
}

pub(crate) fn local_time() -> ZonedDateTime {
    ZonedDateTime::now()
}

impl Opened {
    pub(crate) fn read(repository: Repository) -> GitResult<Self> {
        Ok(Self {
            snapshot: Arc::new(repository.refs()?),
            settings: RepositorySettings::read(&repository),
            repository,
        })
    }

    /// Whether there is anything new to show.
    pub(crate) fn differs_from(&self, other: &Self) -> bool {
        self.snapshot != other.snapshot || self.settings != other.settings
    }

    pub(crate) fn remote_branches(&self) -> Vec<RefName> {
        let names = self.snapshot.refs.iter().map(|reference| &reference.name);
        let branches = names.filter(|name| name.kind() == RefKind::RemoteBranch);
        branches.cloned().collect()
    }

    fn find(&self, name: &RefName) -> Option<&Ref> {
        let mut refs = self.snapshot.refs.iter();
        refs.find(|reference| reference.name == *name)
    }

    pub(crate) fn commit_of(&self, name: &RefName) -> Option<CommitId> {
        Some(self.find(name)?.commit)
    }

    pub(crate) fn upstream_of(&self, name: &RefName) -> Option<&RefName> {
        self.find(name)?.upstream.as_ref()
    }

    /// The ref of a configured remote that a branch follows.
    pub(crate) fn followed_by(&self, branch: &RefName) -> Option<&RemoteRef> {
        let followed = self.find(branch)?.follows.as_ref()?;
        let is_known = self.snapshot.remotes.contains(&followed.remote);
        is_known.then_some(followed)
    }

    /// What a branch of a remote is called without the name of the remote.
    pub(crate) fn local_name(&self, name: &RefName) -> BString {
        let split = self.snapshot.split_remote(name);
        let branch = split.map(|(_, branch)| branch);
        branch.unwrap_or(name.short()).to_owned()
    }

    pub(crate) fn heading(&self, user: &User) -> Heading {
        let location = self.repository.location();
        let name = spell_controls(&location.name()).into_owned();
        let parent = location.work_dir.as_deref().and_then(Path::parent);
        Heading {
            title: match parent {
                Some(parent) => format!("{name} ({})", spell_controls(&user.abbreviate(parent))),
                None => name.clone(),
            },
            branch: match &self.snapshot.head {
                Head::Branch { name, .. } => spell_controls(&name.to_string()).into_owned(),
                Head::Detached(_) => "HEAD".to_owned(),
                Head::Unborn(_) | Head::Unreadable => String::new(),
            },
            window: format!("{name} - gitgrs"),
        }
    }
}

impl KeptFilter {
    fn read(repository: &Repository) -> Self {
        let flag = |key: &str| repository.config_flag(key).unwrap_or_default();
        if !flag("gitg.filter.path-use-repo-config") {
            return Self::default();
        }
        let paths = repository.config_value("gitg.filter.path");
        Self {
            is_kept: true,
            paths: paths.unwrap_or_default(),
            only_labelled: flag("gitg.filter.decorated"),
        }
    }
}

impl RepositorySettings {
    /// What is wrong with the configuration.
    pub(crate) fn complaint(&self) -> Option<Notice> {
        if let Some(broken) = self.actions.broken.first() {
            return Some(Notice {
                title: format!("The custom action “{broken}” is left out"),
                text: "A quotation in one of its commands does not end.".to_owned(),
                remedy: None,
                severity: Severity::Warning,
            });
        }
        let invalid = self.links.invalid.first()?;
        Some(Notice {
            title: format!("The custom link “{invalid}” is left out"),
            text: "Its pattern in the configuration is not a regular expression.".to_owned(),
            remedy: None,
            severity: Severity::Warning,
        })
    }

    fn read(repository: &Repository) -> Self {
        let value = |key: &str| repository.config_value(key);
        let main_remote = value("gitg.main-remote");
        Self {
            main_remote: main_remote.map(RemoteName::new).and_then(Result::ok),
            links: MessageLinks::read(repository),
            actions: CustomActions::read(repository),
            filter: KeptFilter::read(repository),
            mainline: read_mainline(repository),
        }
    }
}

/// The refs that the configuration keeps in the first lanes.
pub(crate) fn read_mainline(repository: &Repository) -> Vec<RefName> {
    match repository.config_value("gitg.mainline") {
        Some(configured) => split_names(configured.as_ref(), |name| repository.has_ref(name)),
        None => default_branch(repository).into_iter().collect(),
    }
}

/// The branch that is a mainline unless the configuration names others.
pub(crate) fn default_branch(repository: &Repository) -> Option<RefName> {
    let name = repository.config_value("init.defaultBranch")?;
    RefName::new(format!("refs/heads/{name}")).ok()
}

/// Read a list of refs with commas between them. A comma is part of a name if there is a ref
/// with that name.
fn split_names(list: &BStr, is_ref: impl Fn(&RefName) -> bool) -> Vec<RefName> {
    let mut names = Vec::new();
    let mut rest = Some(list);
    while let Some(list) = rest {
        let ends = list.find_iter(",").chain([list.len()]);
        let parts = ends.filter_map(|end| list.split_at_checked(end));
        let mut parts = parts.map(|(name, rest)| (name.trim(), rest));
        let first = parts.next();
        let whole = parts.find(|(name, _)| RefName::new(*name).is_ok_and(|name| is_ref(&name)));
        let Some((name, after)) = whole.or(first) else {
            break;
        };
        names.extend(RefName::new(name));
        rest = after.strip_prefix(b",").map(BStr::new);
    }
    names
}

#[cfg(test)]
mod tests;
