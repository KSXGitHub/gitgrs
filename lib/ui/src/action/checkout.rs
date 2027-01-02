use super::{
    branch::{judge_name, ref_field, remote_branches},
    job::{Job, in_form, with_hook},
    menu::Lines,
};
use crate::{
    dialog::{FIRST_FIELD, Form, FormDialog, NameDraft, Readiness, text_field},
    env::Env,
    notice::Notice,
    operation::Outcome,
    repository::Opened,
};
use bstr::BString;
use egui::Ui;
use gitgrs_change::{CheckoutTarget, create_branch};
use gitgrs_git::{BranchName, RefName};
use gitgrs_worker::Task;
use std::sync::Arc;

pub(super) fn checkout(opened: &Opened, target: CheckoutTarget, env: &mut Env<'_>) {
    let name = match &target {
        CheckoutTarget::Branch(branch) => branch.to_string(),
        CheckoutTarget::Commit(commit) => commit.to_string(),
    };
    let job = Job {
        title: format!("Check out “{name}”"),
        failure: "Failed to check out",
        repository: opened.repository.clone(),
        run: Arc::new(move |repository, cancel| {
            let hook = gitgrs_change::checkout(repository, &target, cancel)?;
            let message = match &target {
                CheckoutTarget::Branch(branch) => format!("“{branch}” is checked out."),
                CheckoutTarget::Commit(commit) => {
                    format!("{commit} is checked out, and HEAD is detached.")
                }
            };
            Ok(Outcome::done(with_hook(message, hook)))
        }),
    };
    job.start(env);
}

struct CheckoutRemote {
    opened: Arc<Opened>,
    name: NameDraft,
    /// The name that came from the chosen branch, unless the user has typed another one.
    suggested: BString,
    chosen: Option<RefName>,
    choices: Lines<RefName>,
    tracks: bool,
}

pub(super) fn checkout_remote(opened: &Arc<Opened>, name: &RefName, env: &mut Env<'_>) {
    let suggested = opened.local_name(name);
    let form = CheckoutRemote {
        name: suggested.clone().into(),
        suggested,
        chosen: Some(name.clone()),
        choices: remote_branches(opened),
        tracks: true,
        opened: Arc::clone(opened),
    };
    FormDialog::open(form, env);
}

impl CheckoutRemote {
    /// Whether the chosen branch is fetched from a remote, which a local one can follow.
    fn can_track(&self) -> bool {
        let chosen = self.chosen.as_ref();
        chosen.is_some_and(|name| self.opened.snapshot.tracking.origin(name).is_ok())
    }
}

impl Form for CheckoutRemote {
    fn title(&self) -> String {
        "Check out remote branch".to_owned()
    }

    fn confirm(&self) -> &'static str {
        "Check out"
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        let before = self.chosen.clone();
        let is_entered = text_field(ui, "Local branch name", &mut self.name.text, *FIRST_FIELD);
        ref_field(ui, "Remote branch", None, &self.choices, &mut self.chosen);
        let can_track = self.can_track();
        let mut is_ticked = self.tracks && can_track;
        ui.add_enabled_ui(can_track, |ui| {
            let checkbox = ui.checkbox(&mut is_ticked, "Track remote branch");
            if checkbox.changed() {
                self.tracks = is_ticked;
            }
            checkbox.on_disabled_hover_text("No remote is configured to fetch this branch");
        });
        if let Some(chosen) = self.chosen.as_ref().filter(|_| before != self.chosen) {
            let suggested = self.opened.local_name(chosen);
            if self.name.name() == self.suggested {
                self.name = suggested.clone().into();
            }
            self.suggested = suggested;
        }
        is_entered
    }

    fn readiness(&self) -> Readiness {
        judge_name(self.name.name(), BranchName::new)
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let branch = BranchName::new(self.name.name()).ok()?;
        let chosen = self.chosen.clone()?;
        let at = self.opened.commit_of(&chosen)?;
        let upstream = (self.tracks && self.can_track()).then_some(chosen);
        let opened = Arc::clone(&self.opened);
        let failure = "Failed to create branch";
        Some(in_form(
            &self.opened.repository,
            failure,
            env,
            move |repository, _| {
                create_branch(repository, &branch, at, upstream.as_ref())?;
                let target = CheckoutTarget::Branch(branch);
                Ok(Outcome::then(move |env| checkout(&opened, target, env)))
            },
        ))
    }
}
