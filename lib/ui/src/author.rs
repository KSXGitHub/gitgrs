//! Who signs the commits.

use crate::{
    dialog::{FIRST_FIELD, Form, FormDialog, NameDraft, Readiness, text_field},
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
    repository::Opened,
    user::User,
};
use bstr::{BStr, BString, ByteSlice};
use egui::{Id, Label, RichText, Ui};
use gitgrs_change::{ChangeResult, ConfigFile, set_config_values};
use gitgrs_git::Repository;
use gitgrs_text::spell_controls;
use gitgrs_worker::Task;
use std::sync::Arc;

const KEYS: [&str; 2] = ["user.name", "user.email"];

/// A key of the configuration, and what it is to be.
type Value = (&'static str, BString);

/// A name and an e-mail address, as they are in the fields.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Details {
    name: NameDraft,
    email: NameDraft,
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
        let [name, email] = values.map(|value| value.unwrap_or_default().into());
        Self { name, email }
    }
}

impl Details {
    /// Draw the fields. Returns whether Enter was pressed in one of them.
    fn show(&mut self, ui: &mut Ui) -> bool {
        let in_name = text_field(ui, "Name", &mut self.name.text, *FIRST_FIELD);
        let email = Id::unique("author e-mail");
        let in_email = text_field(ui, "E-mail address", &mut self.email.text, email);
        in_name || in_email
    }

    /// Git leaves these signs out of a commit without an error.
    fn holds_a_sign_of_git(&self) -> bool {
        let signs = ['<', '>', '\n', '\r', '\0'];
        self.name.text.contains(signs) || self.email.text.contains(signs)
    }

    fn all(&self) -> Vec<Value> {
        let drafts = [&self.name, &self.email];
        let values = KEYS.into_iter().zip(drafts);
        values.map(|(key, draft)| (key, draft.name())).collect()
    }

    fn changed(&self) -> Vec<Value> {
        let drafts = [&self.name, &self.email];
        let values = KEYS.into_iter().zip(drafts);
        let changed = values.filter(|(_, draft)| draft.is_changed());
        changed.map(|(key, draft)| (key, draft.name())).collect()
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

    /// What has to be written. The fields may show other bytes than the file has, so those that
    /// the user has left alone stay out.
    fn values(&self) -> Vec<Value> {
        match &self.local {
            None => self.global.changed(),
            Some(local) if !local.overrides => Details::default().all(),
            Some(local) if local.exists => local.details.changed(),
            Some(local) => local.details.all(),
        }
    }
}

impl Form for AuthorForm {
    fn title(&self) -> String {
        match &self.local {
            Some(local) => format!("{}: Author details", local.name),
            None => "Author details".to_owned(),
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
        let label = format!(
            "Override global details for repository {}",
            spell_controls(&local.name),
        );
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
        let values = self.values();
        if values.is_empty() {
            return None;
        }
        let repository = self.local.as_ref().map(|local| local.repository.clone());
        let user = Arc::clone(&self.user);
        Some(env.spawner.spawn_writing(move |_, _| {
            let values: Vec<(&str, &BStr)> = values
                .iter()
                .map(|(key, value)| (*key, value.as_bstr()))
                .collect();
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
