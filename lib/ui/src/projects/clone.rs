use crate::{
    bidi::line_field,
    dialog::{FIRST_FIELD, Form, FormDialog, Readiness, text_field},
    directory::DirectoryDialog,
    env::{Effect, Env},
    notice::{Notice, sentence},
    operation::{self, Outcome},
    repository::now,
};
use egui::{Align, Id, Label, Layout, RichText, Ui};
use gitgrs_remote::{
    CloneOptions, CloneReport, RemoteError, RemoteUrl, Session, clone as clone_repository,
    target_directory_name,
};
use gitgrs_text::spell_controls;
use gitgrs_worker::Task;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};

/// Asks what to clone, and where to.
struct CloneForm {
    url: String,
    /// The directory that the clone gets a directory in, as the user writes it.
    folder: String,
    is_bare: bool,
    /// Where the clone goes, once the URL says what it is called.
    target: Option<PathBuf>,
    shown_target: String,
    /// What the user has chosen in the dialog for a directory.
    chosen: (Sender<PathBuf>, Receiver<PathBuf>),
}

pub(crate) fn ask(env: &mut Env<'_>) {
    let preferred = env.preferences.general.clone_directory.clone();
    let folder = preferred.map(PathBuf::from);
    let folder = folder.as_ref().unwrap_or(&env.user.home);
    let form = CloneForm {
        url: String::new(),
        folder: env.user.abbreviate(folder),
        is_bare: false,
        target: None,
        shown_target: String::new(),
        chosen: channel(),
    };
    FormDialog::open(form, env);
}

/// The directory that a clone goes into.
fn target(url: &str, folder: &Path, is_bare: bool) -> Option<PathBuf> {
    Some(folder.join(target_directory_name(url, is_bare)?))
}

/// Say no before anything is started if the directory holds something.
fn check_target(target: &Path) -> Result<(), Notice> {
    let refuse = |reason: &io::Error| {
        let reason = format!("{}: {reason}", target.display());
        Notice::error("Nothing can be cloned to there", &reason)
    };
    let mut entries = match fs::read_dir(target) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(refuse(&error)),
    };
    match entries.next() {
        None => Ok(()),
        Some(_) => Err(refuse(&io::Error::other("it is there and not empty"))),
    }
}

impl Form for CloneForm {
    fn title(&self) -> String {
        "Clone repository".to_owned()
    }

    fn confirm(&self) -> &'static str {
        "Clone"
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> bool {
        if let Ok(chosen) = self.chosen.1.try_recv() {
            self.folder = env.user.abbreviate(&chosen);
        }
        let in_url = text_field(ui, "Remote URL", &mut self.url, *FIRST_FIELD);
        let label = ui.label("Local folder");
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Browse…").clicked() {
                    self.browse(env);
                }
                let id = Id::unique("clone folder");
                let field = line_field(ui, &mut self.folder, id, |field| {
                    field.desired_width(f32::INFINITY)
                });
                field.labelled_by(label.id);
            })
        });
        ui.checkbox(
            &mut self.is_bare,
            "Bare repository, without a working directory",
        );
        let folder = env.user.expand(self.folder.trim());
        self.target = target(&self.url, &folder, self.is_bare);
        self.shown_target = match &self.target {
            Some(target) => env.user.abbreviate(target),
            None => String::new(),
        };
        // The line is there from the start, so that the dialog keeps its size.
        let text = if self.target.is_some() {
            format!("Clones to {}", spell_controls(&self.shown_target))
        } else {
            String::new()
        };
        ui.add(Label::new(RichText::new(text).color(env.theme.ink.dim)).wrap());
        in_url
    }

    fn readiness(&self) -> Readiness {
        if self.url.trim().is_empty() || self.folder.trim().is_empty() {
            return Readiness::Incomplete;
        }
        if let Err(error) = RemoteUrl::parse(self.url.trim()) {
            return Readiness::Invalid(sentence(&error.to_string()));
        }
        if self.target.is_none() {
            return Readiness::Invalid("The URL does not say what is to be cloned".to_owned());
        }
        Readiness::Ready
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let clone = Clone {
            url: RemoteUrl::parse(self.url.trim()).ok()?,
            target: self.target.clone()?,
            shown_target: self.shown_target.clone(),
            is_bare: self.is_bare,
        };
        let folder = env.user.expand(self.folder.trim());
        env.files.preferences.update(move |preferences| {
            preferences.general.clone_directory = Some(folder.clone().into());
        });
        let task = env.spawner.spawn(move |_, _| {
            check_target(&clone.target)?;
            Ok(Outcome::then(|env| clone.start(env)))
        });
        Some(task)
    }
}

impl CloneForm {
    fn browse(&self, env: &mut Env<'_>) {
        let chosen = self.chosen.0.clone();
        let start = env.user.expand(self.folder.trim());
        DirectoryDialog::new("Local folder", "Choose", start)
            .may_be_new()
            // The form can be gone by then.
            .then(move |choice, _| drop(chosen.send(choice.path)), env);
    }
}

/// A clone that is ready to start.
struct Clone {
    url: RemoteUrl,
    target: PathBuf,
    shown_target: String,
    is_bare: bool,
}

impl Clone {
    fn start(self, env: &mut Env<'_>) {
        let files = Arc::clone(env.files);
        let credentials = env.credentials.clone();
        let title = format!("Cloning to {}", self.shown_target);
        operation::start(title, env, move |cancel, progress| {
            let session = Session {
                cancel: cancel.clone(),
                progress: progress.clone(),
                ..Session::new(credentials)
            };
            let options = CloneOptions { bare: self.is_bare };
            let report = match clone_repository(&self.url, &self.target, options, &session) {
                Ok(report) => report,
                // Nothing is left of it.
                Err(RemoteError::Cancelled) => return Ok(Outcome::default()),
                Err(error) => return Err(Notice::error("Failed to clone repository", &error)),
            };
            let address = report.repository.address().to_owned();
            let message = describe(&report);
            let added = address.clone();
            files
                .projects
                .update(move |projects| projects.touch(&added, now()));
            let open = move |env: &mut Env<'_>| env.emit(Effect::Open(address));
            Ok(Outcome::done(message).with_offer("Open", open))
        });
    }
}

fn describe(report: &CloneReport) -> String {
    let failures = report.submodule_failures.iter();
    let failures = failures.map(|failure| {
        let (path, error) = (&failure.path, &failure.error);
        format!("The submodule {path} could not be cloned: {error}.")
    });
    let message = "The clone is complete.".to_owned();
    let lines: Vec<_> = [message].into_iter().chain(failures).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests;
