use super::{because, branch::set_config, job::in_form};
use crate::{
    dialog::{FIRST_FIELD, Form, FormDialog, Question, Readiness, text_field},
    env::Env,
    notice::Notice,
    operation::{self, Outcome},
    repository::Opened,
};
use bstr::{BString, ByteSlice};
use egui::{Id, Ui};
use gitgrs_change::{add_remote, remove_remote, rename_remote, set_remote_url};
use gitgrs_git::{RemoteName, Repository};
use gitgrs_remote::{
    FetchOptions, FetchReport, RefUpdate, RefUpdateKind, RemoteError, Session, TagPolicy,
};
use gitgrs_worker::Task;

/// How many refs are listed before the rest is only counted.
const LISTED: usize = 12;

pub(super) fn fetch(opened: &Opened, remote: RemoteName, tags: TagPolicy, env: &mut Env<'_>) {
    fetch_from(opened.repository.clone(), remote, tags, env);
}

fn fetch_from(repository: Repository, remote: RemoteName, tags: TagPolicy, env: &mut Env<'_>) {
    let credentials = env.credentials.clone();
    operation::start(
        format!("Fetching from {remote}"),
        env,
        move |cancel, progress| {
            let session = Session {
                cancel: cancel.clone(),
                progress: progress.clone(),
                ..Session::new(credentials)
            };
            let options = FetchOptions { tags, prune: false };
            match gitgrs_remote::fetch(&repository, &remote, options, &session) {
                Ok(report) => Ok(Outcome {
                    is_partial: report.updates.iter().any(is_left_out),
                    ..Outcome::done(summary(&report))
                }),
                Err(RemoteError::Cancelled) => Ok(Outcome::default()),
                Err(error) => Err(Notice::error(
                    format!("Failed to fetch from {remote}"),
                    &error,
                )),
            }
        },
    );
}

/// Whether a ref stays as it was although the remote has something else.
fn is_left_out(update: &RefUpdate) -> bool {
    matches!(update.kind, RefUpdateKind::Rejected(_))
}

fn summary(report: &FetchReport) -> String {
    if report.updates.is_empty() {
        return "Everything is up to date.".to_owned();
    }
    let mut updates: Vec<_> = report.updates.iter().collect();
    // What did not happen has to be among those that are listed.
    updates.sort_by_key(|update| !is_left_out(update));
    let lines = updates.into_iter().take(LISTED).map(|update| {
        let what = match &update.kind {
            RefUpdateKind::New => "new",
            RefUpdateKind::FastForward => "updated",
            RefUpdateKind::Forced => "updated, and some commits are gone",
            RefUpdateKind::Deleted => "deleted",
            RefUpdateKind::Rejected(reason) => &match update.old {
                Some(_) => format!("not updated, because {reason}"),
                None => format!("not created, because {reason}"),
            },
        };
        format!("{} ({what})", update.name.short())
    });
    let mut lines: Vec<_> = lines.collect();
    let rest = report.updates.len().saturating_sub(LISTED);
    if rest > 0 {
        lines.push(format!("and {rest} more"));
    }
    lines.join("\n")
}

/// Asks for the name and the URL of a remote.
struct RemoteForm {
    repository: Repository,
    /// The remote that is to change, or nothing for a new one.
    remote: Option<RemoteName>,
    name: String,
    url: String,
    old_url: String,
}

pub(super) fn add(opened: &Opened, env: &mut Env<'_>) {
    let form = RemoteForm {
        repository: opened.repository.clone(),
        remote: None,
        name: String::new(),
        url: String::new(),
        old_url: String::new(),
    };
    FormDialog::open(form, env);
}

pub(super) fn edit(opened: &Opened, remote: RemoteName, env: &mut Env<'_>) {
    let url = opened
        .repository
        .config_value(&format!("remote.{remote}.url"));
    let url = url.unwrap_or_default().to_string();
    let form = RemoteForm {
        repository: opened.repository.clone(),
        name: remote.to_string(),
        remote: Some(remote),
        old_url: url.clone(),
        url,
    };
    FormDialog::open(form, env);
}

impl RemoteForm {
    fn add(&self, name: RemoteName, env: &Env<'_>) -> Task<Outcome, Notice> {
        let url = BString::from(self.url.trim());
        in_form(
            &self.repository,
            "Failed to add remote",
            env,
            move |repository, _| {
                add_remote(repository, &name, url.as_bstr())?;
                let repository = repository.reopen()?;
                Ok(Outcome::then(move |env| {
                    fetch_from(repository, name, TagPolicy::Automatic, env);
                }))
            },
        )
    }

    fn edit(&self, from: RemoteName, to: RemoteName, env: &Env<'_>) -> Task<Outcome, Notice> {
        let url = BString::from(self.url.trim());
        let has_new_url = url != self.old_url;
        in_form(
            &self.repository,
            "Failed to edit remote",
            env,
            move |repository, _| {
                let new_url = has_new_url.then_some(url.as_bstr());
                if from != to {
                    rename_remote(repository, &from, &to, new_url)?;
                } else if let Some(url) = new_url {
                    set_remote_url(repository, &from, url)?;
                }
                Ok(Outcome::default())
            },
        )
    }
}

impl Form for RemoteForm {
    fn title(&self) -> String {
        match &self.remote {
            Some(remote) => format!("Edit “{remote}”"),
            None => "Create remote".to_owned(),
        }
    }

    fn confirm(&self) -> &'static str {
        match self.remote {
            Some(_) => "Save",
            None => "Add",
        }
    }

    fn show(&mut self, ui: &mut Ui, _: &mut Env<'_>) -> bool {
        let in_name = text_field(ui, "Remote name", &mut self.name, *FIRST_FIELD);
        let in_url = text_field(ui, "Remote URL", &mut self.url, Id::unique("remote url"));
        in_name || in_url
    }

    fn readiness(&self) -> Readiness {
        if self.url.trim().is_empty() {
            return Readiness::Incomplete;
        }
        super::branch::judge(&self.name, RemoteName::new)
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let name = RemoteName::new(self.name.trim()).ok()?;
        Some(match self.remote.clone() {
            Some(from) => self.edit(from, name, env),
            None => self.add(name, env),
        })
    }
}

pub(super) fn ask_to_remove(opened: &Opened, remote: RemoteName, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    let text = format!(
        "“{remote}” will be forgotten, and with it its branches as they are known here. \
         Nothing changes on the remote itself.",
    );
    let remove = move |env: &mut Env<'_>| {
        operation::start(format!("Removing {remote}"), env, move |_, _| {
            remove_remote(&repository, &remote).map_err(because("Failed to remove remote"))?;
            Ok(Outcome::default())
        });
    };
    Question::new("Confirm remote deletion", text)
        .then("Remove", remove)
        .destructive()
        .ask(env);
}

pub(super) fn set_main(opened: &Opened, remote: Option<RemoteName>, env: &mut Env<'_>) {
    let value = remote.map(|remote| remote.as_bstr().to_owned());
    set_config(opened, "gitg.main-remote", value.unwrap_or_default(), env);
}
