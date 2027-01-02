use gitgrs_remote::{
    Credential, HostDecision, HostKeyRequest, PassphraseRequest, PasswordAnswer, PasswordRefusal,
    PasswordRequest, Prompt, Secret,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

/// Answers each question with the next prepared answer, and notes what was asked.
/// A question without an answer is cancelled.
#[derive(Clone, Default)]
pub struct Script(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    logins: VecDeque<(&'static str, &'static str)>,
    passphrases: VecDeque<&'static str>,
    host_decisions: VecDeque<HostDecision>,
    questions: Vec<String>,
    is_forgetful: bool,
}

impl Script {
    pub fn with_logins<const COUNT: usize>(
        self,
        logins: [(&'static str, &'static str); COUNT],
    ) -> Self {
        self.0.lock().expect("no panic").logins.extend(logins);
        self
    }

    pub fn with_passphrases<const COUNT: usize>(self, passphrases: [&'static str; COUNT]) -> Self {
        let mut state = self.0.lock().expect("no panic");
        state.passphrases.extend(passphrases);
        drop(state);
        self
    }

    pub fn with_host_decision(self, decision: HostDecision) -> Self {
        let mut state = self.0.lock().expect("no panic");
        state.host_decisions.push_back(decision);
        drop(state);
        self
    }

    /// No password is to be remembered.
    pub fn for_one_operation(self) -> Self {
        self.0.lock().expect("no panic").is_forgetful = true;
        self
    }

    /// Everything that was asked, in short.
    pub fn questions(&self) -> Vec<String> {
        self.0.lock().expect("no panic").questions.clone()
    }
}

fn again(refused: bool) -> &'static str {
    if refused { " again" } else { "" }
}

impl Prompt for Script {
    fn user_password(&self, request: &PasswordRequest) -> Option<PasswordAnswer> {
        let mut state = self.0.lock().expect("no panic");
        let user = request.user.as_deref().unwrap_or("anyone");
        let question = request.question.as_deref().unwrap_or("password");
        let reach = if request.has_helper {
            ", also for the helpers"
        } else {
            ""
        };
        state.questions.push(format!(
            "{question} of {user}{}{reach}",
            match request.refusal {
                Some(PasswordRefusal::NotAllowed) => ", who may not do that",
                refusal => again(refusal.is_some()),
            },
        ));
        let (user, password) = state.logins.pop_front()?;
        Some(PasswordAnswer {
            credential: Credential {
                user: user.to_owned(),
                password: Secret::new(password),
            },
            is_remembered: !state.is_forgetful,
        })
    }

    fn passphrase(&self, request: &PassphraseRequest) -> Option<Secret> {
        let mut state = self.0.lock().expect("no panic");
        let name = request.key_file.file_name().unwrap_or_default();
        state.questions.push(format!(
            "passphrase of {}{}",
            name.display(),
            again(request.refused),
        ));
        state.passphrases.pop_front().map(Secret::new)
    }

    fn trust_host(&self, request: &HostKeyRequest) -> HostDecision {
        let mut state = self.0.lock().expect("no panic");
        let changed = if request.has_other_key {
            " as well"
        } else {
            ""
        };
        state.questions.push(format!(
            "trust {} {}{changed}",
            request.host, request.algorithm,
        ));
        state
            .host_decisions
            .pop_front()
            .unwrap_or(HostDecision::Refuse)
    }
}
