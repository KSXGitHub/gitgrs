pub(crate) use passwords::{Offer, Passwords, gave_up};
pub use prompt::{
    HostDecision, HostKeyRequest, NoPrompt, PassphraseRequest, PasswordAnswer, PasswordRefusal,
    PasswordRequest, Prompt,
};
pub use secret::{Credential, Secret};

use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

mod helper;
mod passwords;
mod prompt;
mod secret;

/// The way to ask the user, and the secrets that were given and accepted since
/// this was created.
///
/// A clone shares both with the original, so a program that keeps one of these
/// asks once for each secret that the user wants it to remember.
#[derive(Clone)]
pub struct Credentials {
    shared: Arc<Shared>,
    /// The passwords that were given for the current operation alone.
    for_operation: Arc<Memory>,
}

struct Shared {
    prompt: Box<dyn Prompt>,
    remembered: Memory,
}

/// Secrets, each under a name for the server or the key that it is for.
#[derive(Default)]
struct Memory(Mutex<BTreeMap<String, Credential>>);

impl Memory {
    fn get(&self, origin: &str) -> Option<Credential> {
        self.secrets().get(origin).cloned()
    }

    fn insert(&self, origin: String, credential: Credential) {
        self.secrets().insert(origin, credential);
    }

    fn remove(&self, origin: &str) {
        self.secrets().remove(origin);
    }

    fn secrets(&self) -> MutexGuard<'_, BTreeMap<String, Credential>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Credentials(..)")
    }
}

impl Credentials {
    pub fn new(prompt: impl Prompt + 'static) -> Self {
        Self {
            shared: Arc::new(Shared {
                prompt: Box::new(prompt),
                remembered: Memory::default(),
            }),
            for_operation: Arc::default(),
        }
    }

    /// The same credentials without the passwords that were given for one operation
    /// alone.
    pub(crate) fn for_operation(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            for_operation: Arc::default(),
        }
    }

    pub(crate) fn prompt(&self) -> &dyn Prompt {
        self.shared.prompt.as_ref()
    }

    pub(crate) fn recall(&self, origin: &str) -> Option<Credential> {
        self.for_operation
            .get(origin)
            .or_else(|| self.shared.remembered.get(origin))
    }

    /// Keep an answer that was right for as long as the user wants.
    pub(crate) fn keep(&self, origin: String, answer: PasswordAnswer) {
        let memory = if answer.is_remembered {
            &self.shared.remembered
        } else {
            &self.for_operation
        };
        memory.insert(origin, answer.credential);
    }

    pub(crate) fn forget(&self, origin: &str) {
        self.for_operation.remove(origin);
        self.shared.remembered.remove(origin);
    }
}

#[cfg(test)]
mod tests;
