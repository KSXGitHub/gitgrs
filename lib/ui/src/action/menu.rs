pub(super) use refs::{Lines, show_lines};

mod refs;

use super::Action;
use crate::{
    custom::{Offers, Subject},
    history::{Row, RowKey, Section, Target, column_title},
    notice::Notice,
    repository::Opened,
    widget::{context_menu, outline_boxes, shortened},
};
use egui::{Button, Response, Ui};
use gitgrs_change::CheckoutTarget;
use gitgrs_git::{
    BranchName, CommitSummary, Head, OtherRef, OtherTarget, Ref, RefKind, RefName, RemoteName,
    Stash,
};
use gitgrs_remote::{PushSource, TagPolicy};
use gitgrs_settings::Column;
use gitgrs_text::spell_controls;
use gitgrs_worker::Spawner;
use refs::{Purpose, Source, Sources};

/// What is kept for as long as a menu is open.
pub(crate) struct Kept {
    offers: Offers,
    sources: Sources,
}

impl Kept {
    pub(crate) fn new(spawner: &Spawner) -> Self {
        Self {
            offers: Offers::new(spawner),
            sources: Sources::default(),
        }
    }

    pub(crate) fn take_problem(&mut self) -> Option<Notice> {
        self.offers.take_problem()
    }
}

/// The menu that is being drawn.
struct Menu<'frame> {
    opened: &'frame Opened,
    /// The visible columns of the list of commits.
    columns: &'frame [Column],
    /// Whether the sidebar groups branches. Nothing outside it.
    has_groups: Option<bool>,
    kept: &'frame mut Kept,
    chosen: &'frame mut Option<Action>,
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
    has_groups: bool,
    kept: &mut Kept,
) -> Option<Action> {
    let mut chosen = None;
    let menu = Menu {
        opened,
        columns: &[],
        has_groups: Some(has_groups),
        kept,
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
    kept: &mut Kept,
) -> Option<Action> {
    let mut chosen = None;
    let mut menu = Menu {
        opened,
        columns,
        has_groups: None,
        kept,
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
                context_menu(response, |ui| {
                    self.remotes(ui);
                    ui.separator();
                    self.groups(ui);
                });
            }
            RowKey::Section(Section::Branches) | RowKey::Group(_) => {
                context_menu(response, |ui| self.groups(ui));
            }
            RowKey::Section(_) => {}
            RowKey::Remote(remote) => {
                context_menu(response, |ui| self.remote(ui, remote));
            }
            RowKey::DetachedHead => {
                context_menu(response, |ui| self.detached_head(ui));
            }
            RowKey::Ref(name) => {
                context_menu(response, |ui| self.named_ref(ui, name));
            }
            RowKey::Stash(commit) => {
                let mut stashes = snapshot.stashes.iter();
                let found = stashes.find(|stash| stash.commit == *commit);
                if let Some(found) = found {
                    context_menu(response, |ui| self.stash(ui, found));
                }
            }
        }
    }

    /// The menu of a ref, which is looked for only here as every visible row can have one.
    fn named_ref(&mut self, ui: &mut Ui, name: &RefName) {
        let snapshot = &self.opened.snapshot;
        let mut refs = snapshot.refs.iter();
        let mut others = snapshot.others.iter();
        if let Some(found) = refs.find(|reference| reference.name == *name) {
            self.reference(ui, found);
        } else if let Some(other) = others.find(|other| other.name == *name) {
            self.other_ref(ui, other);
        } else {
            ui.close();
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
        let item = ui.add_enabled(obstacle.is_none(), Button::new(spell_controls(label)));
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
        if let Some(action) = self.kept.offers.show(ui, &subject, self.opened) {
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
        let title = format!("Merge into “{}”", shortened(&into.to_string()));
        self.choose_ref(ui, &title, &Purpose::Merge(reference.clone()));
    }

    fn cherry_pick(&mut self, ui: &mut Ui, commit: &CommitSummary) {
        if commit.parents.len() <= 1 {
            self.choose_ref(ui, "Cherry-pick onto", &Purpose::CherryPick(commit.id));
        }
    }

    /// Draw a menu of the refs that suit a purpose, if there are any.
    fn choose_ref(&mut self, ui: &mut Ui, title: &str, purpose: &Purpose) {
        let snapshot = &self.opened.snapshot;
        if !self.kept.sources.has_any(snapshot, purpose) {
            return;
        }
        ui.separator();
        ui.menu_button(title, |ui| {
            let lines = self.kept.sources.lines(snapshot, purpose);
            self.show_sources(ui, &lines, purpose);
        });
    }

    fn show_sources(&mut self, ui: &mut Ui, sources: &Lines<Source>, purpose: &Purpose) {
        let snapshot = &self.opened.snapshot;
        show_lines(
            ui,
            sources,
            |source| source.name(snapshot),
            |ui, label, source| match source {
                Source::Ref(index) => {
                    if ui.button(label).clicked()
                        && let Some(chosen) = snapshot.refs.get(*index)
                    {
                        *self.chosen = purpose.action(&chosen.name);
                    }
                }
                Source::Group(_, sources) => {
                    ui.menu_button(label, |ui| self.show_sources(ui, sources, purpose));
                }
            },
        );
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

    /// Offer to group the branches or to list each of them on its own.
    fn groups(&mut self, ui: &mut Ui) {
        if let Some(has_groups) = self.has_groups {
            let label = "Group branches by prefix";
            self.check(ui, label, has_groups, || Action::ToggleGroups);
        }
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
