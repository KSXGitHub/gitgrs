//! Asking the user for what a server wants to know.
//!
//! A worker that talks to a server waits for the answer. The frame loop shows the question
//! and sends the answer back. Closing the question releases the worker without an answer.

use crate::{
    dialog::Dialog,
    env::{Effect, Env},
};
use dialogs::{HostDialog, SecretDialog};
use gitgrs_remote::{
    Credentials, HostDecision, HostKeyRequest, PassphraseRequest, PasswordAnswer, PasswordRequest,
    Prompt, Secret,
};
use gitgrs_worker::Waker;
use std::sync::mpsc::{Receiver, Sender, channel};

mod dialogs;

/// A question, and where the answer goes.
enum Asked {
    Password(PasswordRequest, Sender<PasswordAnswer>),
    Passphrase(PassphraseRequest, Sender<Secret>),
    HostKey(HostKeyRequest, Sender<HostDecision>),
}

/// The side of the workers.
struct Asker {
    questions: Sender<Asked>,
    waker: Waker,
}

/// The side of the frame loop.
pub(crate) struct Questions(Receiver<Asked>);

/// Create the credentials of this window, which ask through the dialogs of it.
pub(crate) fn credentials(waker: Waker) -> (Credentials, Questions) {
    let (sender, receiver) = channel();
    let asker = Asker {
        questions: sender,
        waker,
    };
    (Credentials::new(asker), Questions(receiver))
}

impl Asker {
    /// Nothing if the user closes the dialog, or the window.
    fn ask<Answer>(&self, question: impl FnOnce(Sender<Answer>) -> Asked) -> Option<Answer> {
        let (sender, receiver) = channel();
        self.questions.send(question(sender)).ok()?;
        self.waker.wake();
        receiver.recv().ok()
    }
}

impl Prompt for Asker {
    fn user_password(&self, request: &PasswordRequest) -> Option<PasswordAnswer> {
        self.ask(|answer| Asked::Password(request.clone(), answer))
    }

    fn passphrase(&self, request: &PassphraseRequest) -> Option<Secret> {
        self.ask(|answer| Asked::Passphrase(request.clone(), answer))
    }

    fn trust_host(&self, request: &HostKeyRequest) -> HostDecision {
        let decision = self.ask(|answer| Asked::HostKey(request.clone(), answer));
        decision.unwrap_or(HostDecision::Refuse)
    }
}

impl Questions {
    /// Nobody asks them, and nobody waits for an answer.
    pub(crate) fn none() -> Self {
        Self(channel().1)
    }

    /// Show what the workers have asked.
    pub(crate) fn show_new(&self, env: &mut Env<'_>) {
        for asked in self.0.try_iter() {
            let dialog: Box<dyn Dialog> = match asked {
                Asked::Password(request, answer) => {
                    Box::new(SecretDialog::password(request, answer))
                }
                Asked::Passphrase(request, answer) => {
                    Box::new(SecretDialog::passphrase(&request, answer))
                }
                Asked::HostKey(request, answer) => Box::new(HostDialog { request, answer }),
            };
            env.emit(Effect::Show(dialog));
        }
    }
}

#[cfg(test)]
mod tests;
