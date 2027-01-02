use super::{
    because,
    checkout::checkout,
    job::in_form,
    menu::{Lines, show_lines},
};
use crate::{
    dialog::{FIRST_FIELD, Form, FormDialog, NameDraft, Question, Readiness, text_field},
    env::{Effect, Env},
    notice::Notice,
    operation::{self, Outcome},
    repository::{Opened, default_branch, read_mainline},
};
use bstr::BString;
use egui::{ComboBox, Ui};
use gitgrs_change::{
    ChangeResult, CheckoutTarget, ConfigFile, MergeState, create_branch, delete_branch, delete_tag,
    empty_config_value, forget_remote_branch, merge_state, rename_branch, rename_tag,
    set_config_value, set_upstream, unset_upstream,
};
use gitgrs_git::{BranchName, CommitId, RefKind, RefName, Repository, TagName};
use gitgrs_text::spell_controls;
use gitgrs_worker::Task;
use std::sync::Arc;

/// Judge the name of a branch or a tag while it is typed.
pub(super) fn judge<Name, Failure: std::fmt::Display>(
    text: &str,
    parse: impl FnOnce(BString) -> Result<Name, Failure>,
) -> Readiness {
    judge_name(text.trim().into(), parse)
}

pub(super) fn judge_name<Name, Failure: std::fmt::Display>(
    name: BString,
    parse: impl FnOnce(BString) -> Result<Name, Failure>,
) -> Readiness {
    if name.is_empty() {
        return Readiness::Incomplete;
    }
    match parse(name) {
        Ok(_) => Readiness::Ready,
        Err(error) => Readiness::Invalid(error.to_string()),
    }
}

struct CreateBranch {
    opened: Arc<Opened>,
    at: CommitId,
    name: String,
    checks_out: bool,
}

pub(super) fn create(opened: &Arc<Opened>, at: CommitId, env: &mut Env<'_>) {
    let form = CreateBranch {
        opened: Arc::clone(opened),
        at,
        name: String::new(),
        checks_out: env.preferences.general.check_out_created_branch,
    };
    FormDialog::open(form, env);
}

impl Form for CreateBranch {
    fn title(&self) -> String {
        "Create branch".to_owned()
    }

    fn confirm(&self) -> &'static str {
        "Create"
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        let is_entered = text_field(ui, "Branch name", &mut self.name, *FIRST_FIELD);
        ui.checkbox(&mut self.checks_out, "Check out the created branch");
        is_entered
    }

    fn readiness(&self) -> Readiness {
        judge(&self.name, BranchName::new)
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let (at, checks_out) = (self.at, self.checks_out);
        env.files.preferences.update(move |preferences| {
            preferences.general.check_out_created_branch = checks_out;
        });
        let name = BranchName::new(self.name.trim()).ok()?;
        let opened = Arc::clone(&self.opened);
        let failure = "Failed to create branch";
        Some(in_form(
            &self.opened.repository,
            failure,
            env,
            move |repository, _| {
                create_branch(repository, &name, at, None)?;
                Ok(Outcome::then(move |env| {
                    if checks_out {
                        checkout(&opened, CheckoutTarget::Branch(name), env);
                    }
                }))
            },
        ))
    }
}

struct Rename {
    repository: Repository,
    from: RefName,
    name: NameDraft,
}

pub(super) fn rename(opened: &Opened, name: &RefName, env: &mut Env<'_>) {
    let form = Rename {
        repository: opened.repository.clone(),
        from: name.clone(),
        name: name.short().into(),
    };
    FormDialog::open(form, env);
}

impl Form for Rename {
    fn title(&self) -> String {
        format!("Rename “{}”", self.from.short())
    }

    fn confirm(&self) -> &'static str {
        "Rename"
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        text_field(ui, "New name", &mut self.name.text, *FIRST_FIELD)
    }

    fn readiness(&self) -> Readiness {
        let name = self.name.name();
        if name == self.from.short() {
            return Readiness::Incomplete;
        }
        match self.from.kind() {
            RefKind::Tag => judge_name(name, TagName::new),
            _ => judge_name(name, BranchName::new),
        }
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let (from, to) = (self.from.clone(), self.name.name());
        let failure = "Failed to rename";
        if let Some(to) = renamed(&from, to.clone()) {
            env.emit(Effect::FollowRename([from.clone(), to]));
        }
        Some(in_form(
            &self.repository,
            failure,
            env,
            move |repository, _| {
                if let Some(branch) = from.branch() {
                    rename_branch(repository, &branch, &BranchName::new(to)?)?;
                } else if let Some(tag) = from.tag() {
                    rename_tag(repository, &tag, &TagName::new(to)?)?;
                }
                Ok(Outcome::default())
            },
        ))
    }
}

/// The ref that a branch or a tag becomes.
fn renamed(from: &RefName, to: BString) -> Option<RefName> {
    match from.kind() {
        RefKind::Branch => BranchName::new(to).ok()?.ref_name().ok(),
        RefKind::Tag => TagName::new(to).ok()?.ref_name().ok(),
        _ => None,
    }
}

struct SetUpstream {
    repository: Repository,
    branch: BranchName,
    current: Option<RefName>,
    chosen: Option<RefName>,
    choices: Lines<RefName>,
}

pub(super) fn choose_upstream(opened: &Opened, branch: BranchName, env: &mut Env<'_>) {
    let name = branch.ref_name().ok();
    let current = name.and_then(|name| opened.upstream_of(&name).cloned());
    let form = SetUpstream {
        repository: opened.repository.clone(),
        branch,
        chosen: current.clone(),
        current,
        choices: remote_branches(opened),
    };
    FormDialog::open(form, env);
}

/// What [`ref_field`] offers where a branch of a remote is wanted.
pub(super) fn remote_branches(opened: &Opened) -> Lines<RefName> {
    Lines::new(opened.remote_branches(), |branch| branch.short().len())
}

/// Let the user choose one of some refs. `none` is the entry for no ref.
pub(super) fn ref_field(
    ui: &mut Ui,
    label: &str,
    none: Option<&str>,
    choices: &Lines<RefName>,
    chosen: &mut Option<RefName>,
) {
    let name = |name: &Option<RefName>| match name {
        Some(name) => spell_controls(&name.short().to_string()).into_owned(),
        None => none.unwrap_or_default().to_owned(),
    };
    ui.label(label);
    let field = ComboBox::from_id_salt(label)
        .width(ui.available_width())
        // The list inside scrolls by itself.
        .height(f32::INFINITY)
        .selected_text(name(chosen));
    field.show_ui(ui, |ui| {
        if let Some(none) = none {
            ui.selectable_value(chosen, None, none);
        }
        let short = |choice: &RefName| choice.short().to_string();
        show_lines(ui, choices, short, |ui, label, choice| {
            let is_chosen = chosen.as_ref() == Some(choice);
            if ui.selectable_label(is_chosen, label).clicked() {
                *chosen = Some(choice.clone());
            }
        });
    });
}

impl Form for SetUpstream {
    fn title(&self) -> String {
        format!("Set upstream of “{}”", self.branch)
    }

    fn confirm(&self) -> &'static str {
        "Set upstream"
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        let none = Some("None");
        ref_field(ui, "Remote branch", none, &self.choices, &mut self.chosen);
        false
    }

    fn readiness(&self) -> Readiness {
        if self.chosen == self.current {
            Readiness::Incomplete
        } else {
            Readiness::Ready
        }
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let (branch, chosen) = (self.branch.clone(), self.chosen.clone());
        let failure = "Failed to set upstream to branch";
        Some(in_form(
            &self.repository,
            failure,
            env,
            move |repository, _| {
                match chosen {
                    Some(upstream) => set_upstream(repository, &branch, &upstream)?,
                    None => unset_upstream(repository, &branch)?,
                }
                Ok(Outcome::default())
            },
        ))
    }
}

/// Ask whether to delete a branch or a tag, and say what would be lost.
pub(super) fn delete(opened: &Opened, name: &RefName, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    let name = name.clone();
    if let Some(tag) = name.tag() {
        let text = format!("The tag “{tag}” will be deleted here. The remotes keep theirs.");
        let delete = move |repository: &Repository| delete_tag(repository, &tag);
        return ask_to_delete("Confirm tag deletion", text, repository, delete).ask(env);
    }
    if name.kind() == RefKind::RemoteBranch {
        let text = format!(
            "The branch “{}” will be deleted here. No remote is configured to fetch it, and \
             nothing changes on a server.",
            name.short(),
        );
        let delete = move |repository: &Repository| forget_remote_branch(repository, &name);
        return ask_to_delete("Confirm branch deletion", text, repository, delete).ask(env);
    }
    let Some(branch) = name.branch() else {
        return;
    };
    if opened.commit_of(&name).is_none() {
        let text = format!("The branch “{branch}” leads to no commit. It will be deleted.");
        let delete = move |repository: &Repository| delete_branch(repository, &branch);
        return ask_to_delete("Confirm branch deletion", text, repository, delete).ask(env);
    }
    // Whether the branch is merged takes a while to find out.
    let job = env.spawner.spawn(move |_, _| {
        let state =
            merge_state(&repository, &branch).map_err(because("Failed to delete branch"))?;
        let text = describe_loss(&branch, state);
        let delete = move |repository: &Repository| delete_branch(repository, &branch);
        Ok(Outcome::then(move |env| {
            ask_to_delete("Confirm branch deletion", text, repository, delete).ask(env);
        }))
    });
    env.emit(Effect::Await(job));
}

fn describe_loss(branch: &BranchName, state: MergeState) -> String {
    let question = format!("The branch “{branch}” will be deleted.");
    if state.is_merged() {
        return question;
    }
    format!("{question} It has commits that are not merged, which may be lost.")
}

fn ask_to_delete(
    title: &'static str,
    text: String,
    repository: Repository,
    delete: impl FnOnce(&Repository) -> ChangeResult<()> + Send + 'static,
) -> Question {
    let job = move |env: &mut Env<'_>| {
        operation::start("Deleting", env, move |_, _| {
            delete(&repository).map_err(because("Failed to delete"))?;
            Ok(Outcome::default())
        });
    };
    Question::new(title, text).then("Delete", job).destructive()
}

/// Keep the history of a ref in the first lanes, or not any longer.
pub(super) fn set_mainline(opened: &Opened, name: RefName, is_mainline: bool, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    operation::start("Changing the configuration", env, move |_, _| {
        write_mainline(&repository, name, is_mainline)
            .map_err(because("The configuration could not be changed"))?;
        Ok(Outcome::default())
    });
}

fn write_mainline(repository: &Repository, name: RefName, is_mainline: bool) -> ChangeResult<()> {
    // The window may not know of the last change yet.
    let repository = repository.reopen()?;
    let mut names = read_mainline(&repository);
    names.retain(|known| *known != name);
    if is_mainline {
        names.push(name);
    }
    if names.is_empty() && default_branch(&repository).is_some() {
        return empty_config_value(&repository, "gitg.mainline");
    }
    let names: Vec<_> = names.iter().map(RefName::as_bstr).collect();
    let names = BString::from(bstr::join(",", names));
    set_config_value(
        &repository,
        ConfigFile::Local,
        "gitg.mainline",
        names.as_ref(),
    )
}

/// Change the configuration of the repository.
pub(crate) fn set_config(opened: &Opened, key: &'static str, value: BString, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    operation::start("Changing the configuration", env, move |_, _| {
        set_config_value(&repository, ConfigFile::Local, key, value.as_ref())
            .map_err(because("The configuration could not be changed"))?;
        Ok(Outcome::default())
    });
}
