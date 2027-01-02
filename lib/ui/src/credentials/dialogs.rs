use crate::{
    dialog::{
        Choice, Confirm, Dialog, FIRST_FIELD, SECRET_FIELD, Step, focus_once, show_buttons,
        text_field,
    },
    env::Env,
};
use egui::{Key, Label, Modifiers, RichText, TextEdit, Ui};
use gitgrs_remote::{
    Credential, HostDecision, HostKeyRequest, PassphraseRequest, PasswordAnswer, PasswordRefusal,
    PasswordRequest, Secret,
};
use gitgrs_text::{spell_controls, spell_controls_in_lines};
use std::{mem, sync::mpsc::Sender};

const NOT_ACCEPTED: &str = "That was not accepted.";
const NOT_ALLOWED: &str = "The server does not allow that with this user and password.";

/// Asks for a password or a passphrase.
pub(super) struct SecretDialog {
    title: String,
    /// What the server asks for, in its own words.
    question: Option<String>,
    /// Why the user is asked again.
    problem: Option<&'static str>,
    /// Nothing for a key, which needs no user.
    user: Option<String>,
    secret: String,
    /// Nothing if the user has no choice.
    is_remembered: Option<bool>,
    /// Whether the credential helpers of git get a password that is remembered.
    has_helper: bool,
    is_new: bool,
    answer: Answer,
}

enum Answer {
    Password(Sender<PasswordAnswer>),
    Passphrase(Sender<Secret>),
}

impl SecretDialog {
    pub(super) fn password(request: PasswordRequest, answer: Sender<PasswordAnswer>) -> Self {
        // What a server asks for in its own words, such as a code, is used once.
        let is_remembered = request.question.is_none().then_some(true);
        Self {
            title: format!("Password required for {}", request.url),
            is_remembered,
            has_helper: request.has_helper,
            question: request.question,
            problem: request.refusal.map(|refusal| match refusal {
                PasswordRefusal::Wrong => NOT_ACCEPTED,
                PasswordRefusal::NotAllowed => NOT_ALLOWED,
            }),
            user: Some(request.user.unwrap_or_default()),
            secret: String::new(),
            is_new: true,
            answer: Answer::Password(answer),
        }
    }

    pub(super) fn passphrase(request: &PassphraseRequest, answer: Sender<Secret>) -> Self {
        Self {
            title: format!("Passphrase required for {}", request.key_file.display()),
            question: None,
            problem: request.refused.then_some(NOT_ACCEPTED),
            user: None,
            secret: String::new(),
            is_remembered: None,
            has_helper: false,
            is_new: true,
            answer: Answer::Passphrase(answer),
        }
    }

    fn show_remember(&mut self, ui: &mut Ui) {
        let Some(is_remembered) = &mut self.is_remembered else {
            return;
        };
        // A helper may write it down for good.
        let text = if self.has_helper {
            "Remember, and give to the credential helper of git"
        } else {
            "Remember until gitgrs ends"
        };
        ui.checkbox(is_remembered, text);
    }

    fn send(&mut self) {
        let secret = Secret::new(mem::take(&mut self.secret));
        // Nobody listens any more if the operation has been cancelled.
        let _ = match &self.answer {
            Answer::Passphrase(answer) => answer.send(secret).ok(),
            Answer::Password(answer) => {
                let user = self.user.take().unwrap_or_default();
                let credential = Credential {
                    user: user.trim().to_owned(),
                    password: secret,
                };
                let answered = PasswordAnswer {
                    credential,
                    is_remembered: self.is_remembered.unwrap_or(false),
                };
                answer.send(answered).ok()
            }
        };
    }
}

impl Dialog for SecretDialog {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        let secret_id = *SECRET_FIELD;
        let needs_user = self.user.as_ref().is_some_and(String::is_empty);
        let first = if needs_user { *FIRST_FIELD } else { secret_id };
        focus_once(ui, &mut self.is_new, first);
        if let Some(problem) = self.problem {
            let text = RichText::new(problem).color(env.theme.ink.error);
            ui.label(text);
        }
        if let Some(question) = &self.question {
            ui.add(Label::new(spell_controls_in_lines(question)).wrap());
        }
        if let Some(user) = &mut self.user
            && text_field(ui, "User name", user, *FIRST_FIELD)
        {
            // Otherwise the same key press would count in the next field too.
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
            ui.memory_mut(|memory| memory.request_focus(secret_id));
        }
        let label = match self.answer {
            Answer::Password(_) => "Password",
            Answer::Passphrase(_) => "Passphrase",
        };
        let label = ui.label(label);
        let field = TextEdit::singleline(&mut self.secret)
            .id(secret_id)
            .password(true)
            .desired_width(f32::INFINITY);
        let field = ui.add(field).labelled_by(label.id);
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        self.show_remember(ui);
        let has_user = self
            .user
            .as_ref()
            .is_none_or(|user| !user.trim().is_empty());
        let confirm = Confirm {
            label: "Continue",
            is_enabled: has_user,
            is_destructive: false,
        };
        let clicked = show_buttons(ui, env, confirm);
        match clicked.or((is_entered && has_user).then_some(Choice::Confirm)) {
            None => Step::Stay,
            Some(Choice::Cancel) => Step::Close,
            Some(Choice::Confirm) => {
                self.send();
                Step::Close
            }
        }
    }
}

/// Asks whether to trust the key of a server.
pub(super) struct HostDialog {
    pub(super) request: HostKeyRequest,
    pub(super) answer: Sender<HostDecision>,
}

impl Dialog for HostDialog {
    fn title(&self) -> String {
        format!("“{}” is not known yet", self.request.host)
    }

    fn show(&mut self, ui: &mut Ui, env: &mut Env<'_>) -> Step {
        let HostKeyRequest {
            host,
            port,
            algorithm,
            fingerprint,
            has_other_key,
        } = &self.request;
        let text = format!(
            "Nothing proves yet that this is {host} on port {port}. Compare the fingerprint of \
             its {algorithm} key with one from a source that you trust.",
        );
        ui.add(Label::new(spell_controls(&text)).wrap());
        let fingerprint = RichText::new(fingerprint).monospace();
        ui.add(Label::new(fingerprint).selectable(true));
        if *has_other_key {
            let text = "This server had a key of another kind so far. Somebody may be in between.";
            ui.add(Label::new(RichText::new(text).color(env.theme.ink.error)).wrap());
        }
        let mut decision = None;
        ui.horizontal(|ui| {
            let choices = [
                ("Cancel", HostDecision::Refuse),
                ("Connect once", HostDecision::TrustOnce),
                ("Trust and remember", HostDecision::TrustAlways),
            ];
            for (label, choice) in choices {
                if ui.button(label).clicked() {
                    decision = Some(choice);
                }
            }
        });
        let Some(decision) = decision else {
            return Step::Stay;
        };
        // Nobody listens any more if the operation has been cancelled.
        let _ = self.answer.send(decision);
        Step::Close
    }
}
