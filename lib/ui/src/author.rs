//! Who signs the commits.

use crate::{
    dialog::{FIRST_FIELD, Form, FormDialog, Readiness, text_field},
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
    repository::Opened,
    user::User,
};
use bstr::BString;
use egui::{Id, Label, RichText, Ui};
use gitgrs_change::{ChangeResult, ConfigFile, set_config_values};
use gitgrs_git::Repository;
use gitgrs_worker::Task;
use std::sync::Arc;

const KEYS: [&str; 2] = ["user.name", "user.email"];

/// A name and an e-mail address, as they are in the fields.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Details {
    name: String,
    email: String,
}

/// Asks for the name and the e-mail address.
struct AuthorForm {
    user: Arc<User>,
    global: Details,
    local: Option<Local>,
}

/// What a repository has instead of the global details.
struct Local {
    repository: Repository,
    name: String,
    details: Details,
    /// Whether the file of the repository has a value.
    exists: bool,
    overrides: bool,
}

impl From<[Option<BString>; 2]> for Details {
    fn from(values: [Option<BString>; 2]) -> Self {
        let [name, email] = values.map(|value| value.unwrap_or_default().to_string());
        Self { name, email }
    }
}

impl Details {
    /// Draw the fields. Returns whether Enter was pressed in one of them.
    fn show(&mut self, ui: &mut Ui) -> bool {
        let in_name = text_field(ui, "Name", &mut self.name, *FIRST_FIELD);
        let email = Id::unique("author e-mail");
        let in_email = text_field(ui, "E-mail address", &mut self.email, email);
        in_name || in_email
    }

    /// Git leaves these signs out of a commit without an error.
    fn holds_a_sign_of_git(&self) -> bool {
        let signs = ['<', '>', '\n', '\r', '\0'];
        self.name.contains(signs) || self.email.contains(signs)
    }

    fn values(&self) -> [(&'static str, &bstr::BStr); 2] {
        let [name, email] = KEYS;
        let text = [self.name.as_str(), self.email.as_str()];
        let [name_text, email_text] = text.map(bstr::BStr::new);
        [(name, name_text), (email, email_text)]
    }
}

/// Show the dialog, once the details are read. They are those of a repository if there is
/// one, and those of the user otherwise.
pub(crate) fn show(opened: Option<&Opened>, env: &mut Env<'_>) {
    let repository = opened.map(|opened| opened.repository.clone());
    let user = Arc::clone(env.user);
    let job = env.spawner.spawn(move |_, _| {
        let form = read(repository, user)
            .map_err(|error| Notice::error("The author details could not be read", &error))?;
        Ok(Outcome::then(|env| FormDialog::open(form, env)))
    });
    env.emit(Effect::Await(job));
}

fn read(repository: Option<Repository>, user: Arc<User>) -> ChangeResult<AuthorForm> {
    let global = Details::from(user.config()?.values(KEYS)?);
    // The repository keeps the configuration it was opened with.
    let repository = repository.map(|known| known.reopen()).transpose()?;
    let local = repository.map(|repository| {
        let values = KEYS.map(|key| repository.local_config_value(key));
        let exists = values.iter().any(Option::is_some);
        Local {
            name: repository.location().name(),
            details: if exists {
                values.into()
            } else {
                global.clone()
            },
            repository,
            exists,
            overrides: exists,
        }
    });
    Ok(AuthorForm {
        user,
        global,
        local,
    })
}

impl AuthorForm {
    /// Whether saving deletes what the repository has of its own.
    fn deletes_local(&self) -> bool {
        let mut local = self.local.iter();
        local.any(|local| local.exists && !local.overrides)
    }

    /// The details that the fields hold, if they can be edited.
    fn edited(&self) -> Option<&Details> {
        match &self.local {
            None => Some(&self.global),
            Some(local) => local.overrides.then_some(&local.details),
        }
    }
}

impl Form for AuthorForm {
    fn title(&self) -> String {
        match &self.local {
            Some(local) => format!("{}: Author Details", local.name),
            None => "Author Details".to_owned(),
        }
    }

    fn confirm(&self) -> &'static str {
        if self.deletes_local() {
            "Use global details"
        } else {
            "Save"
        }
    }

    fn is_destructive(&self) -> bool {
        self.deletes_local()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> bool {
        let explain = |ui: &mut Ui, text: &str, colour| {
            ui.add(Label::new(RichText::new(text).color(colour)).wrap());
        };
        let dim = env.theme.ink.dim;
        let Some(local) = &mut self.local else {
            let text = "Every repository without details of its own uses these.";
            explain(ui, text, dim);
            return self.global.show(ui);
        };
        let label = format!("Override global details for repository {}", local.name);
        ui.checkbox(&mut local.overrides, label);
        let is_entered = if local.overrides {
            local.details.show(ui)
        } else {
            let mut shown = self.global.clone();
            ui.add_enabled_ui(false, |ui| shown.show(ui)).inner
        };
        if self.deletes_local() {
            let text = "The name and the e-mail address of this repository will be deleted.";
            explain(ui, text, env.theme.ink.warning);
        }
        is_entered
    }

    fn readiness(&self) -> Readiness {
        if self.edited().is_some_and(Details::holds_a_sign_of_git) {
            let reason = "Neither a name nor an e-mail address can hold < or >";
            return Readiness::Invalid(reason.to_owned());
        }
        Readiness::Ready
    }

    fn submit(&mut self, env: &mut Env<'_>) -> Option<Task<Outcome, Notice>> {
        let details = self.edited().cloned().unwrap_or_default();
        let repository = self.local.as_ref().map(|local| local.repository.clone());
        let user = Arc::clone(&self.user);
        Some(env.spawner.spawn_writing(move |_, _| {
            let values = details.values();
            let saved = match &repository {
                Some(repository) => set_config_values(repository, ConfigFile::Local, &values),
                None => user.config().and_then(|config| config.set(&values)),
            };
            saved
                .map_err(|error| Notice::error("The author details could not be saved", &error))?;
            Ok(Outcome::default())
        }))
    }
}

#[cfg(test)]
mod tests;
