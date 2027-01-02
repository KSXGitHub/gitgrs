//! What the menus offer, and what becomes of it.

pub(crate) use branch::set_config;
pub(crate) use menu::{Kept, activate, commit_menu, sidebar_menu};

use crate::{
    custom::{self, Subject},
    env::{Effect, Env, WindowCommand},
    notice::Notice,
    patch,
    repository::Opened,
};
use gitgrs_change::CheckoutTarget;
use gitgrs_custom_action::CustomAction;
use gitgrs_git::{BranchName, CommitId, RefKind, RefName, RemoteName, Stash, TagName, TagObjectId};
use gitgrs_remote::{PushSource, TagPolicy};
use gitgrs_settings::Column;
use std::{fmt::Display, sync::Arc};

mod branch;
mod checkout;
mod combine;
mod hooks;
mod job;
mod menu;
mod push;
mod remote;
mod stash;
mod tag;

/// Something that a menu offers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    CreateBranch(CommitId),
    CreateTag(CommitId),
    Checkout(CheckoutTarget),
    /// Create a local branch that follows one of a remote.
    CheckoutRemote(RefName),
    SetUpstream(BranchName),
    Rename(RefName),
    Delete(RefName),
    CopyName(String),
    ShowTag(TagName, TagObjectId),
    Fetch {
        remotes: Vec<RemoteName>,
        tags: TagPolicy,
    },
    Push(PushSource),
    Merge {
        source: RefName,
        into: BranchName,
    },
    CherryPick {
        commit: CommitId,
        onto: BranchName,
    },
    AddRemote,
    EditRemote(RemoteName),
    RemoveRemote(RemoteName),
    /// The remote that comes first, or nothing for the one that git would take.
    SetMainRemote(Option<RemoteName>),
    /// Say whether the history of a ref stays in the first lanes.
    SetMainline {
        name: RefName,
        is_mainline: bool,
    },
    PopStash(Stash),
    DropStash(Stash),
    ToggleColumn(Column),
    ToggleGroups,
    CreatePatch(CommitId),
    /// Run something that the configuration adds to the menus.
    RunCustom(Box<CustomAction>, Subject),
}

/// Describe a failure for the user.
fn because<Failure: Display + 'static>(title: impl Into<String>) -> impl FnOnce(Failure) -> Notice {
    move |failure| Notice::error(title, &failure)
}

impl Action {
    pub(crate) fn perform(self, opened: &Arc<Opened>, env: &mut Env<'_>) {
        match self {
            Self::CreateBranch(at) => branch::create(opened, at, env),
            Self::SetUpstream(branch) => branch::choose_upstream(opened, branch, env),
            Self::Rename(name) => branch::rename(opened, &name, env),
            Self::Delete(name) => match name.kind() {
                RefKind::RemoteBranch => push::delete_remote_branch(opened, &name, env),
                _ => branch::delete(opened, &name, env),
            },
            Self::CreateTag(at) => tag::create(opened, at, env),
            Self::ShowTag(name, tag) => tag::show(opened, &name, tag, env),
            Self::Checkout(target) => checkout::checkout(opened, target, env),
            Self::CheckoutRemote(name) => checkout::checkout_remote(opened, &name, env),
            Self::Merge { source, into } => combine::merge(opened, source, into, env),
            Self::CherryPick { commit, onto } => combine::cherry_pick(opened, commit, onto, env),
            Self::CopyName(name) => {
                env.command(WindowCommand::SetPrimarySelection(name.clone()));
                env.emit(Effect::CopyText(name));
            }
            Self::Push(source) => push::push(opened, source, env),
            Self::PopStash(stash) => stash::pop(opened, stash, env),
            Self::DropStash(stash) => stash::ask_to_drop(opened, stash, env),
            Self::ToggleColumn(column) => toggle_column(column, env),
            Self::ToggleGroups => {
                let preferences = &env.files.preferences;
                preferences.update(|preferences| preferences.history.group_branches ^= true);
            }
            Self::CreatePatch(commit) => patch::save_commit(opened, commit, env),
            Self::RunCustom(action, subject) => custom::run(*action, subject, opened, env),
            _ => self.perform_on_remote(opened, env),
        }
    }

    fn perform_on_remote(self, opened: &Arc<Opened>, env: &mut Env<'_>) {
        match self {
            Self::Fetch { remotes, tags } => {
                for remote in remotes {
                    remote::fetch(opened, remote, tags, env);
                }
            }
            Self::AddRemote => remote::add(opened, env),
            Self::EditRemote(remote) => remote::edit(opened, remote, env),
            Self::RemoveRemote(remote) => remote::ask_to_remove(opened, remote, env),
            Self::SetMainRemote(remote) => remote::set_main(opened, remote, env),
            Self::SetMainline { name, is_mainline } => {
                branch::set_mainline(opened, name, is_mainline, env);
            }
            _ => {}
        }
    }
}

/// Show a column, or hide it unless it is the last one.
fn toggle_column(column: Column, env: &Env<'_>) {
    env.files.preferences.update(move |preferences| {
        let columns = &mut preferences.general.columns;
        if !columns.contains(&column) {
            columns.push(column);
        } else if columns.len() > 1 {
            columns.retain(|shown| *shown != column);
        }
    });
}

#[cfg(test)]
mod tests;
