use super::Action;
use crate::{
    custom::{Offers, Subject},
    history::{Row, RowKey, Section, Target, column_title},
    repository::Opened,
    widget::{context_menu, outline_boxes, shortened},
};
use egui::{Button, Response, ScrollArea, Ui};
use gitgrs_change::CheckoutTarget;
use gitgrs_git::{
    BranchName, CommitSummary, Head, OtherRef, OtherTarget, Ref, RefKind, RefName, RemoteName,
    Stash,
};
use gitgrs_remote::{PushSource, TagPolicy};
use gitgrs_settings::Column;

/// How high a menu of refs can be before it scrolls.
const LONGEST_MENU: f32 = 420.0;

/// The menu that is being drawn.
struct Menu<'frame> {
    opened: &'frame Opened,
    /// The visible columns of the list of commits.
    columns: &'frame [Column],
    offers: &'frame mut Offers,
    chosen: &'frame mut Option<Action>,
}

/// What can be merged into a branch.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Sources {
    pub(super) upstream: Option<RefName>,
    pub(super) branches: Vec<RefName>,
    pub(super) remotes: Vec<(RemoteName, Vec<RefName>)>,
    pub(super) tags: Vec<RefName>,
}

fn refs_menu(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.menu_button(label, |ui| {
        ScrollArea::vertical()
            .max_height(LONGEST_MENU)
            .show(ui, add);
    });
}

/// Everything but what points at the same commit as the branch.
pub(super) fn merge_sources(opened: &Opened, into: &Ref) -> Sources {
    let snapshot = &opened.snapshot;
    let others = snapshot
        .refs
        .iter()
        .filter(|other| other.commit != into.commit);
    let mut sources = Sources {
        remotes: snapshot
            .remotes
            .iter()
            .map(|remote| (remote.clone(), Vec::new()))
            .collect(),
        ..Sources::default()
    };
    for other in others {
        let name = other.name.clone();
        if into.upstream.as_ref() == Some(&name) {
            sources.upstream = Some(name);
            continue;
        }
        match name.kind() {
            RefKind::Branch => sources.branches.push(name),
            RefKind::Tag => sources.tags.push(name),
            RefKind::RemoteBranch => {
                let remote = snapshot.split_remote(&name).map(|(remote, _)| remote);
                let mut remotes = sources.remotes.iter_mut();
                let group = remotes.find(|(known, _)| Some(known) == remote);
                if let Some((_, branches)) = group {
                    branches.push(name);
                }
            }
            RefKind::Stash | RefKind::Other => {}
        }
    }
    sources.remotes.retain(|(_, branches)| !branches.is_empty());
    sources
}

/// What a double click on a row of the sidebar does.
pub(crate) fn activate(row: &RowKey, opened: &Opened) -> Option<Action> {
    let RowKey::Ref(name) = row else {
        return None;
    };
    opened.commit_of(name)?;
    if let Some(branch) = name.branch() {
        let is_head = opened.snapshot.head.branch() == Some(&branch);
        return (!is_head).then_some(Action::Checkout(CheckoutTarget::Branch(branch)));
    }
    let is_remote = name.kind() == RefKind::RemoteBranch;
    is_remote.then(|| Action::CheckoutRemote(name.clone()))
}

pub(crate) fn sidebar_menu(
    response: &Response,
    row: &Row,
    opened: &Opened,
    offers: &mut Offers,
) -> Option<Action> {
    let mut chosen = None;
    let menu = Menu {
        opened,
        columns: &[],
        offers,
        chosen: &mut chosen,
    };
    menu.attach(response, &row.key);
    chosen
}

/// The menu of a commit, or of a label next to it.
pub(crate) fn commit_menu(
    response: &Response,
    target: Target<'_>,
    opened: &Opened,
    columns: &[Column],
    offers: &mut Offers,
) -> Option<Action> {
    let mut chosen = None;
    let mut menu = Menu {
        opened,
        columns,
        offers,
        chosen: &mut chosen,
    };
    match target {
        Target::Label(label) => menu.attach(response, &label.key),
        Target::Commit(commit) => {
            context_menu(response, |ui| menu.commit(ui, commit));
        }
    }
    chosen
}

impl Menu<'_> {
    fn attach(mut self, response: &Response, key: &RowKey) {
        let snapshot = &self.opened.snapshot;
        match key {
            RowKey::AllCommits => {}
            RowKey::Section(Section::Remotes) => {
                context_menu(response, |ui| self.remotes(ui));
            }
            RowKey::Section(_) => {}
            RowKey::Remote(remote) => {
                context_menu(response, |ui| self.remote(ui, remote));
            }
            RowKey::DetachedHead => {
                context_menu(response, |ui| self.detached_head(ui));
            }
            RowKey::Ref(name) => {
                let mut refs = snapshot.refs.iter();
                let found = refs.find(|reference| reference.name == *name);
                let mut others = snapshot.others.iter();
                if let Some(found) = found {
                    context_menu(response, |ui| self.reference(ui, found));
                } else if let Some(other) = others.find(|other| other.name == *name) {
                    context_menu(response, |ui| self.other_ref(ui, other));
                }
            }
            RowKey::Stash(index) => {
                let mut stashes = snapshot.stashes.iter();
                let found = stashes.find(|stash| stash.index == *index);
                if let Some(found) = found {
                    context_menu(response, |ui| self.stash(ui, found));
                }
            }
        }
    }

    fn commit(&mut self, ui: &mut Ui, commit: &CommitSummary) {
        let CommitSummary { id, .. } = *commit;
        self.item(ui, "Create branch…", None, || Action::CreateBranch(id));
        self.item(ui, "Create tag…", None, || Action::CreateTag(id));
        self.item(ui, "Check out detached", None, || {
            Action::Checkout(CheckoutTarget::Commit(id))
        });
        self.cherry_pick(ui, commit);
        ui.separator();
        let sha = id.to_string();
        let label = format!("Push “{}”…", sha.get(..10).unwrap_or_default());
        self.item(ui, &label, self.nowhere_to_push(), || {
            Action::Push(PushSource::Object(id.into()))
        });
        self.item(ui, "Copy SHA", None, || Action::CopyName(sha));
        let is_merge = commit.parents.len() > 1;
        let obstacle = is_merge.then_some("A merge is no change that could be applied");
        self.item(ui, "Create patch…", obstacle, || Action::CreatePatch(id));
        let mut stashes = self.opened.snapshot.stashes.iter();
        if let Some(stash) = stashes.find(|stash| stash.commit == id) {
            ui.separator();
            ui.menu_button("Stash", |ui| self.stash(ui, stash));
        }
        self.custom(ui, Subject::Commit(id));
        ui.separator();
        self.choose_columns(ui);
    }

    fn detached_head(&mut self, ui: &mut Ui) {
        let Head::Detached(commit) = self.opened.snapshot.head else {
            return;
        };
        self.item(ui, "Create branch…", None, || {
            Action::CreateBranch(commit)
        });
        self.item(ui, "Create tag…", None, || Action::CreateTag(commit));
    }

    /// Draw an item, which cannot be chosen while there is an obstacle.
    fn item(
        &mut self,
        ui: &mut Ui,
        label: &str,
        obstacle: Option<&str>,
        action: impl FnOnce() -> Action,
    ) {
        let item = ui.add_enabled(obstacle.is_none(), Button::new(label));
        if item.clicked() {
            *self.chosen = Some(action());
        }
        if let Some(obstacle) = obstacle {
            item.on_disabled_hover_text(obstacle);
        }
    }

    /// Why nothing can be fetched.
    fn no_remote(&self) -> Option<&'static str> {
        let has_none = self.opened.snapshot.remotes.is_empty();
        has_none.then_some("This repository has no remote yet")
    }

    /// Why nothing can be pushed, and what to do about it.
    fn nowhere_to_push(&self) -> Option<&'static str> {
        self.no_remote().and(Some(
            "This repository has no remote yet.\nRight-click “Remotes” in the sidebar to add one.",
        ))
    }

    /// An item that is either on or off.
    fn check(
        &mut self,
        ui: &mut Ui,
        label: &str,
        is_on: bool,
        action: impl FnOnce() -> Action,
    ) -> Response {
        let mut is_ticked = is_on;
        let show = |ui: &mut Ui| {
            outline_boxes(ui);
            ui.checkbox(&mut is_ticked, label)
        };
        let item = ui.scope(show).inner;
        if item.clicked() {
            *self.chosen = Some(action());
        }
        item
    }

    fn reference(&mut self, ui: &mut Ui, reference: &Ref) {
        self.changes(ui, reference);
        ui.separator();
        self.transfers(ui, reference);
        if let Some(branch) = reference.name.branch() {
            self.merge(ui, reference, &branch);
        }
        if let Some((name, tag)) = reference.name.tag().zip(reference.tag) {
            ui.separator();
            self.item(ui, "Show tag info", None, || Action::ShowTag(name, tag));
        }
        ui.separator();
        if !self.columns.is_empty() {
            self.choose_columns(ui);
        }
        let is_mainline = self.opened.settings.mainline.contains(&reference.name);
        self.check(ui, "Mainline", is_mainline, || Action::SetMainline {
            name: reference.name.clone(),
            is_mainline: !is_mainline,
        });
        self.custom(ui, Subject::Ref(reference.name.clone()));
    }

    /// The menu of a ref that leads to no commit.
    fn other_ref(&mut self, ui: &mut Ui, other: &OtherRef) {
        let name = &other.name;
        let is_ours = matches!(name.kind(), RefKind::Branch | RefKind::Tag);
        let obstacle = match other.target {
            _ if !is_ours => Some("Only local branches and tags can be deleted here"),
            // Git cannot delete it either.
            OtherTarget::Damaged(_) => Some("It goes away once you delete its damaged file"),
            _ => None,
        };
        self.item(ui, "Delete…", obstacle, || Action::Delete(name.clone()));
        self.item(ui, "Copy name", None, || {
            Action::CopyName(name.short().to_string())
        });
    }

    /// What the configuration adds to the menu.
    fn custom(&mut self, ui: &mut Ui, subject: Subject) {
        if let Some(action) = self.offers.show(ui, &subject, self.opened) {
            *self.chosen = Some(Action::RunCustom(Box::new(action), subject));
        }
    }

    fn changes(&mut self, ui: &mut Ui, reference: &Ref) {
        let name = &reference.name;
        let kind = name.kind();
        let branch = name.branch();
        let is_head = branch.is_some() && branch.as_ref() == self.opened.snapshot.head.branch();
        self.item(ui, "Create branch…", None, || {
            Action::CreateBranch(reference.commit)
        });
        if let Some(branch) = &branch {
            self.item(ui, "Set upstream branch…", None, || {
                Action::SetUpstream(branch.clone())
            });
        }
        self.item(ui, "Create tag…", None, || {
            Action::CreateTag(reference.commit)
        });
        if let Some(branch) = &branch {
            let obstacle = is_head.then_some("This branch is checked out already");
            self.item(ui, "Check out", obstacle, || {
                Action::Checkout(CheckoutTarget::Branch(branch.clone()))
            });
        } else if kind == RefKind::RemoteBranch {
            self.item(ui, "Check out…", None, || {
                Action::CheckoutRemote(name.clone())
            });
        }
        let is_named_here = matches!(kind, RefKind::Branch | RefKind::Tag);
        let obstacle = (!is_named_here).then_some("Only local branches and tags can be renamed");
        self.item(ui, "Rename…", obstacle, || Action::Rename(name.clone()));
        let obstacle = if is_head {
            Some("This branch is checked out. Check out another one first")
        } else {
            let can_go = is_named_here || kind == RefKind::RemoteBranch;
            (!can_go).then_some("Only branches and tags can be deleted here")
        };
        self.item(ui, "Delete…", obstacle, || Action::Delete(name.clone()));
        self.item(ui, "Copy name", None, || {
            Action::CopyName(name.short().to_string())
        });
    }

    fn transfers(&mut self, ui: &mut Ui, reference: &Ref) {
        let name = &reference.name;
        let followed = match name.kind() {
            RefKind::RemoteBranch => Some(name),
            _ => reference.upstream.as_ref(),
        };
        let origin = followed.and_then(|name| self.opened.snapshot.tracking.origin(name).ok());
        let remote = match origin {
            Some(origin) => Some(origin.remote),
            None => followed
                .and_then(|name| self.opened.snapshot.split_remote(name))
                .map(|(remote, _)| remote.clone()),
        };
        if let Some(remote) = remote {
            self.fetch(ui, &remote);
        }
        if name.kind() != RefKind::RemoteBranch {
            let label = format!("Push “{}”…", shortened(&name.short().to_string()));
            self.item(ui, &label, self.nowhere_to_push(), || {
                Action::Push(PushSource::Ref(name.clone()))
            });
        }
    }

    /// Fetch from a remote, without tags while Shift is down.
    fn fetch(&mut self, ui: &mut Ui, remote: &RemoteName) {
        let (label, tags) = if ui.input(|input| input.modifiers.shift) {
            (
                format!("Fetch from {remote} (without tags)"),
                TagPolicy::None,
            )
        } else {
            (format!("Fetch from {remote}"), TagPolicy::Automatic)
        };
        self.item(ui, &label, None, || Action::Fetch {
            remotes: vec![remote.clone()],
            tags,
        });
    }

    fn merge(&mut self, ui: &mut Ui, reference: &Ref, into: &BranchName) {
        let sources = merge_sources(self.opened, reference);
        if sources == Sources::default() {
            return;
        }
        ui.separator();
        let title = format!("Merge into “{}”", shortened(&into.to_string()));
        refs_menu(ui, &title, |ui| {
            self.sources(ui, sources.upstream.as_slice(), into);
            self.sources(ui, &sources.branches, into);
            for (remote, branches) in &sources.remotes {
                refs_menu(ui, &remote.to_string(), |ui| {
                    self.sources(ui, branches, into)
                });
            }
            if !sources.tags.is_empty() {
                refs_menu(ui, "Tags", |ui| self.sources(ui, &sources.tags, into));
            }
        });
    }

    fn sources(&mut self, ui: &mut Ui, sources: &[RefName], into: &BranchName) {
        for source in sources {
            let name = shortened(&source.short().to_string());
            self.item(ui, &name, None, || Action::Merge {
                source: source.clone(),
                into: into.clone(),
            });
        }
    }

    fn cherry_pick(&mut self, ui: &mut Ui, commit: &CommitSummary) {
        let refs = self.opened.snapshot.refs.iter();
        let others = refs.filter(|reference| reference.commit != commit.id);
        let branches: Vec<_> = others
            .filter_map(|reference| reference.name.branch())
            .collect();
        if commit.parents.len() > 1 || branches.is_empty() {
            return;
        }
        ui.separator();
        refs_menu(ui, "Cherry-pick onto", |ui| {
            for branch in branches {
                let name = shortened(&branch.to_string());
                self.item(ui, &name, None, || Action::CherryPick {
                    commit: commit.id,
                    onto: branch.clone(),
                });
            }
        });
    }

    fn remotes(&mut self, ui: &mut Ui) {
        self.item(ui, "Add a new remote…", None, || Action::AddRemote);
        let remotes = self.opened.snapshot.remotes.clone();
        self.item(ui, "Fetch all remotes", self.no_remote(), || {
            Action::Fetch {
                remotes,
                tags: TagPolicy::Automatic,
            }
        });
    }

    fn remote(&mut self, ui: &mut Ui, remote: &RemoteName) {
        self.fetch(ui, remote);
        self.item(ui, "Edit remote…", None, || {
            Action::EditRemote(remote.clone())
        });
        self.item(ui, "Remove remote…", None, || {
            Action::RemoveRemote(remote.clone())
        });
        ui.separator();
        let is_main = self.opened.settings.main_remote.as_ref() == Some(remote);
        let item = self.check(ui, "Main remote", is_main, || {
            Action::SetMainRemote((!is_main).then(|| remote.clone()))
        });
        item.on_hover_text("Picked for a push, unless the branch has an upstream");
    }

    fn stash(&mut self, ui: &mut Ui, stash: &Stash) {
        self.item(ui, "Pop", None, || Action::PopStash(stash.clone()));
        self.item(ui, "Drop…", None, || Action::DropStash(stash.clone()));
    }

    fn choose_columns(&mut self, ui: &mut Ui) {
        ui.menu_button("Visible columns", |ui| {
            for column in Column::ALL {
                let is_shown = self.columns.contains(&column);
                self.check(ui, column_title(column), is_shown, || {
                    Action::ToggleColumn(column)
                });
            }
        });
    }
}
