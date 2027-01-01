use crate::{avatar, date, dialog::text_field, env::Env, repository::now, theme::SMALL_TEXT_SIZE};
use bstr::{BString, ByteSlice};
use egui::{Id, Label, RichText, Ui};
use gitgrs_git::{Identity, Signature, Timestamp};

const AVATAR: f32 = 50.0;

/// Who the commit is by, which the user can change.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AuthorField {
    /// Who it would be by otherwise.
    original: Signature,
    /// Whether the commit keeps the date of an earlier one.
    is_dated: bool,
    name: String,
    email: String,
    is_open: bool,
}

/// Somebody else than git would take.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct OtherAuthor {
    identity: Identity,
    /// Nothing for the time at which the commit is made.
    date: Option<Timestamp>,
}

impl OtherAuthor {
    pub(super) fn signature(self) -> Signature {
        Signature {
            identity: self.identity,
            timestamp: self.date.unwrap_or_else(Timestamp::now_here),
        }
    }
}

impl AuthorField {
    pub(super) fn new(original: Signature, is_dated: bool) -> Self {
        Self {
            name: original.identity.name.to_string(),
            email: original.identity.email.to_string(),
            original,
            is_dated,
            is_open: false,
        }
    }

    /// What is wrong with what the user has entered.
    pub(super) fn problem(&self) -> Option<&'static str> {
        let is_blank = |text: &str| text.trim().is_empty();
        let is_broken = |text: &str| text.contains(['<', '>', '\n']);
        if is_blank(&self.name) || is_blank(&self.email) {
            Some("The author needs a name and an e-mail address")
        } else if is_broken(&self.name) || is_broken(&self.email) {
            Some("The author cannot contain “<” or “>”")
        } else {
            None
        }
    }

    /// The author, if the user has changed it.
    pub(super) fn changed(&self) -> Option<OtherAuthor> {
        let Identity { name, email } = &self.original.identity;
        let is_same = |text: &str, bytes: &BString| *bytes.to_str_lossy() == *text;
        if is_same(&self.name, name) && is_same(&self.email, email) {
            // Their bytes may be other ones than those on screen.
            return None;
        }
        Some(OtherAuthor {
            identity: Identity {
                name: self.name.trim().into(),
                email: self.email.trim().into(),
            },
            date: self.is_dated.then_some(self.original.timestamp),
        })
    }

    pub(super) fn show(&mut self, ui: &mut Ui, env: &Env<'_>) {
        let identity = Identity {
            name: self.name.as_str().into(),
            email: self.email.as_str().into(),
        };
        ui.horizontal(|ui| {
            if self.is_open {
                // No server is asked about an address that is only half written.
                avatar::show_initials(ui, &identity, AVATAR);
            } else {
                avatar::show(ui, &identity, AVATAR, env);
            }
            ui.vertical(|ui| self.show_details(ui, &identity, env));
        });
        if self.is_open {
            ui.columns_const(|[left, right]| {
                text_field(
                    left,
                    "Author name",
                    &mut self.name,
                    Id::unique("author name"),
                );
                let id = Id::unique("author e-mail");
                text_field(right, "Author e-mail", &mut self.email, id);
            });
        }
    }

    /// Say who it is, and since when if the commit is an earlier one.
    fn show_details(&mut self, ui: &mut Ui, identity: &Identity, env: &Env<'_>) {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.add(Label::new(identity.to_string()).selectable(true).truncate());
            if !self.is_open && ui.link("Change author").clicked() {
                self.is_open = true;
            }
        });
        if self.is_dated {
            let date = date::describe(self.original.timestamp, now());
            let date = RichText::new(date).size(SMALL_TEXT_SIZE);
            ui.label(date.color(env.theme.ink.dim));
        }
    }
}

#[cfg(test)]
mod tests;
