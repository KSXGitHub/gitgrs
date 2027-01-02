use bstr::BString;
use clap::{ArgAction, Parser};
use gitgrs_settings::Activity;
use gitgrs_ui::{Start, StartSelection};
use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf};

/// Look at a git repository, and change it.
///
/// Every repository gets a window of its own. Without one, gitgrs opens the repository that
/// holds the current directory, or the list of projects if there is none.
#[derive(Debug, Parser)]
#[command(name = "gitgrs", version, disable_version_flag = true)]
pub(crate) struct Arguments {
    /// Directories in repositories, or file:// URIs of them
    #[arg(value_name = "REPOSITORY")]
    pub(crate) repositories: Vec<OsString>,

    /// What to show first: history or commit
    #[arg(long, value_name = "NAME")]
    activity: Option<String>,

    /// Show the changes to commit first, as --activity commit does
    #[arg(long, short, conflicts_with = "activity")]
    commit: bool,

    /// Show the list of projects instead of the repository of the current directory
    #[arg(long = "no-wd")]
    pub(crate) ignores_directory: bool,

    /// Create a repository where there is none yet
    #[arg(long = "init")]
    pub(crate) creates: bool,

    /// The value of GIT_WORK_TREE, which this program hands on to itself
    #[arg(long, value_name = "DIRECTORY", hide = true)]
    pub(crate) work_tree: Option<OsString>,

    #[command(flatten)]
    selection: Selection,

    /// Print the version
    #[arg(long, short, visible_short_alias = 'V', action = ArgAction::Version)]
    version: Option<bool>,
}

/// What the history starts with. The first of these wins.
#[derive(clap::Args, Debug)]
struct Selection {
    /// Start with the history of every ref
    #[arg(long, short)]
    all: bool,

    /// Start with the history of every branch
    #[arg(long, short)]
    branches: bool,

    /// Start with the history of every branch of a remote
    #[arg(long, short)]
    remotes: bool,

    /// Start with the history of every tag
    #[arg(long, short)]
    tags: bool,

    /// Start with the history of a branch or a tag
    #[arg(long, short, value_name = "REF")]
    select_reference: Option<OsString>,
}

impl Arguments {
    /// What a window shows that opens a repository, or else the list of projects.
    pub(crate) fn start_on(&self, repository: Option<PathBuf>) -> Start {
        Start {
            repository,
            activity: self.activity(),
            selection: self.selection(),
            work_tree: None,
        }
    }

    /// What to show first, unless that is up to the preferences.
    fn activity(&self) -> Option<Activity> {
        if self.commit {
            return Some(Activity::Commit);
        }
        activity_named(self.activity.as_deref()?)
    }

    /// A name that stands for nothing that could be shown first.
    pub(crate) fn unknown_activity(&self) -> Option<&str> {
        let name = self.activity.as_deref()?;
        (!name.is_empty() && activity_named(name).is_none()).then_some(name)
    }

    fn selection(&self) -> StartSelection {
        let selection = &self.selection;
        let chosen = [
            (selection.all, StartSelection::AllCommits),
            (selection.branches, StartSelection::Branches),
            (selection.remotes, StartSelection::Remotes),
            (selection.tags, StartSelection::Tags),
        ];
        let named = selection.select_reference.clone().map(OsString::into_vec);
        let named = named.map(BString::from).map(StartSelection::Ref);
        let mut chosen = chosen.into_iter().filter(|(is_chosen, _)| *is_chosen);
        let chosen = chosen.next().map(|(_, selection)| selection);
        chosen.or(named).unwrap_or_default()
    }
}

fn activity_named(name: &str) -> Option<Activity> {
    match name {
        "history" => Some(Activity::History),
        "commit" => Some(Activity::Commit),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
