use super::Plan;
use crate::{
    action::menu::show_lines,
    dialog::{FIRST_FIELD, Form, NameDraft, Readiness, text_field},
    env::Env,
    notice::Notice,
    operation::Outcome,
    repository::Opened,
};
use bstr::{BString, ByteSlice};
use egui::{ComboBox, Ui};
use gitgrs_git::{BranchName, InvalidName, RefKind, RefName, RemoteName, RemoteRef, TagName};
use gitgrs_remote::{PushSource, PushSpec};
use gitgrs_text::spell_controls;
use gitgrs_worker::Task;
use std::sync::Arc;

/// What the ref on the remote is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TargetKind {
    Branch,
    Tag,
    /// It is spelled in full.
    Custom,
}

/// Where to push to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Target {
    pub(super) remote: Option<RemoteName>,
    pub(super) kind: TargetKind,
    pub(super) name: NameDraft,
}

/// The refs that are likely to be meant.
struct Choices {
    /// What they depend on.
    kind: TargetKind,
    remote: Option<RemoteName>,
    names: Vec<BString>,
}

pub(super) struct PushForm {
    opened: Arc<Opened>,
    source: PushSource,
    target: Target,
    choices: Choices,
    /// Whether the user wants the [`follower`](Self::follower) to get an upstream, if there is one.
    sets_upstream: bool,
    force: bool,
}

/// Guess where the user wants to push to.
///
/// A branch goes where it came from, and any other ref to the only remote, under the name that it
/// has here. Of several remotes it is the one that the user has made the main one. Without that, the
/// user chooses, because a wrong guess could publish the ref in the wrong place.
fn suggest(opened: &Opened, source: &PushSource) -> Target {
    let name = match source {
        PushSource::Ref(name) => Some(name),
        PushSource::Object(_) => None,
    };
    if let Some(followed) = name.and_then(|name| opened.followed_by(name)) {
        let branch = followed.name.branch();
        let (kind, name) = match &branch {
            Some(branch) => (TargetKind::Branch, branch.as_bstr()),
            None => (TargetKind::Custom, followed.name.as_bstr()),
        };
        return Target {
            remote: Some(followed.remote.clone()),
            kind,
            name: name.into(),
        };
    }
    let kind = match name.map(RefName::kind) {
        Some(RefKind::Tag) => TargetKind::Tag,
        Some(RefKind::Other | RefKind::Stash) => TargetKind::Custom,
        _ => TargetKind::Branch,
    };
    // `short` leaves the name of a ref of another kind whole.
    let same_name = name.map(RefName::short);
    let main = opened.settings.main_remote.as_ref();
    let remote = match opened.snapshot.remotes.as_slice() {
        [only] => Some(only),
        several => several.iter().find(|remote| Some(*remote) == main),
    };
    Target {
        remote: remote.cloned(),
        kind,
        name: same_name.unwrap_or_default().into(),
    }
}

impl Target {
    fn ref_name(&self) -> Result<RefName, InvalidName> {
        let name = self.name.name();
        match self.kind {
            TargetKind::Branch => BranchName::new(name)?.ref_name(),
            TargetKind::Tag => TagName::new(name)?.ref_name(),
            TargetKind::Custom => RefName::new(name),
        }
    }

    fn choices(&self, opened: &Opened) -> Choices {
        let names = opened.snapshot.refs.iter().map(|reference| &reference.name);
        let names = match (self.kind, &self.remote) {
            (TargetKind::Branch, Some(remote)) => {
                let branches = opened.snapshot.tracking.branches(remote, names);
                let names = branches.iter().map(BranchName::as_bstr);
                names.map(ToOwned::to_owned).collect()
            }
            (TargetKind::Tag, _) => {
                let tags = names.filter_map(RefName::tag);
                tags.map(|tag| tag.as_bstr().to_owned()).collect()
            }
            _ => Vec::new(),
        };
        Choices {
            kind: self.kind,
            remote: self.remote.clone(),
            names,
        }
    }
}

impl PushForm {
    pub(super) fn new(opened: Arc<Opened>, source: PushSource) -> Self {
        let has_upstream = match &source {
            PushSource::Ref(name) => {
                opened.upstream_of(name).is_some() || opened.followed_by(name).is_some()
            }
            PushSource::Object(_) => false,
        };
        let target = suggest(&opened, &source);
        Self {
            choices: target.choices(&opened),
            target,
            opened,
            source,
            sets_upstream: !has_upstream,
            force: false,
        }
    }

    /// The local branch, if it could follow what it is pushed to and does not do so yet.
    fn follower(&self) -> Option<BranchName> {
        let PushSource::Ref(name) = &self.source else {
            return None;
        };
        let branch = name.branch()?;
        let pushed = RemoteRef {
            remote: self.target.remote.clone()?,
            name: self.target.ref_name().ok()?,
        };
        pushed.name.branch()?;
        (self.opened.followed_by(name) != Some(&pushed)).then_some(branch)
    }

    fn show_source(&self, ui: &mut Ui) {
        let (kind, name) = match &self.source {
            PushSource::Object(id) => ("Commit", id.to_string()),
            PushSource::Ref(name) => {
                let kind = match name.kind() {
                    RefKind::Branch => "Branch",
                    RefKind::Tag => "Tag",
                    _ => "Reference",
                };
                (kind, name.short().to_string())
            }
        };
        ui.label(format!("{kind} to push: {}", spell_controls(&name)));
    }

    fn show_remotes(&mut self, ui: &mut Ui) {
        let remote = self.target.remote.as_ref();
        let label = |remote: &RemoteName| spell_controls(&remote.to_string()).into_owned();
        let text = remote.map(label);
        let text = text.unwrap_or_else(|| "Choose a remote".to_owned());
        ui.label("Remote");
        let field = ComboBox::from_id_salt("remote").width(ui.available_width());
        field.selected_text(text).show_ui(ui, |ui| {
            for remote in &self.opened.snapshot.remotes {
                let text = label(remote);
                ui.selectable_value(&mut self.target.remote, Some(remote.clone()), text);
            }
        });
    }

    fn show_kinds(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let kinds = [
                (TargetKind::Branch, "Branch"),
                (TargetKind::Tag, "Tag"),
                (TargetKind::Custom, "Custom"),
            ];
            for (kind, label) in kinds {
                ui.radio_value(&mut self.target.kind, kind, label);
            }
            if self.choices.kind != self.target.kind || self.choices.remote != self.target.remote {
                self.choices = self.target.choices(&self.opened);
            }
            ui.add_enabled_ui(!self.choices.names.is_empty(), |ui| {
                ui.menu_button("Choose", |ui| self.show_choices(ui));
            });
        });
    }

    fn show_choices(&mut self, ui: &mut Ui) {
        let name = &mut self.target.name;
        let choices = &self.choices.names;
        show_lines(
            ui,
            choices,
            |choice| choice.as_bstr(),
            |ui, label, choice| {
                if ui.button(label).clicked() {
                    *name = choice.clone().into();
                }
            },
        );
    }

    fn show_options(&mut self, ui: &mut Ui) {
        let can_follow = self.follower().is_some();
        // The box is ticked only if the push would set the upstream.
        let mut is_ticked = can_follow && self.sets_upstream;
        ui.add_enabled_ui(can_follow, |ui| {
            if ui.checkbox(&mut is_ticked, "Set upstream").changed() {
                self.sets_upstream = is_ticked;
            }
        });
        ui.checkbox(&mut self.force, "Force");
    }
}

impl Form for PushForm {
    fn title(&self) -> String {
        "Push reference".to_owned()
    }

    fn confirm(&self) -> &'static str {
        "Push"
    }

    fn is_destructive(&self) -> bool {
        self.force
    }

    fn show(&mut self, ui: &mut Ui, _env: &mut Env<'_>) -> bool {
        self.show_source(ui);
        self.show_remotes(ui);
        let label = "Remote reference";
        let is_entered = text_field(ui, label, &mut self.target.name.text, *FIRST_FIELD);
        self.show_kinds(ui);
        self.show_options(ui);
        is_entered
    }

    fn readiness(&self) -> Readiness {
        if self.target.remote.is_none() || self.target.name.name().is_empty() {
            return Readiness::Incomplete;
        }
        match self.target.ref_name() {
            Ok(_) => Readiness::Ready,
            Err(error) => Readiness::Invalid(error.to_string()),
        }
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let plan = Plan {
            repository: self.opened.repository.clone(),
            remote: self.target.remote.clone()?,
            spec: PushSpec {
                source: Some(self.source.clone()),
                destination: self.target.ref_name().ok()?,
                force: self.force,
                expected: None,
            },
            follower: self.follower().filter(|_| self.sets_upstream),
        };
        plan.confirm(env);
        None
    }
}
