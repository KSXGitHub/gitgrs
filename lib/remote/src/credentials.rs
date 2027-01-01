pub(crate) use passwords::{Offer, Passwords, gave_up};
pub use prompt::{
    HostDecision, HostKeyRequest, NoPrompt, PassphraseRequest, PasswordRequest, Prompt,
};
pub use secret::{Credential, Secret};

use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

mod helper;
mod passwords;
mod prompt;
mod secret;

/// The way to ask the user, and the secrets that were given and accepted since
/// this was created.
///
/// A clone shares both with the original, so a program that keeps one of these
/// asks for each secret once.
#[derive(Clone)]
pub struct Credentials(Arc<Shared>);

struct Shared {
    prompt: Box<dyn Prompt>,
    passwords: Mutex<BTreeMap<String, Credential>>,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Credentials(..)")
    }
}

impl Credentials {
    pub fn new(prompt: impl Prompt + 'static) -> Self {
        Self(Arc::new(Shared {
            prompt: Box::new(prompt),
            passwords: Mutex::default(),
        }))
    }

    pub(crate) fn prompt(&self) -> &dyn Prompt {
        self.0.prompt.as_ref()
    }

    pub(crate) fn recall(&self, origin: &str) -> Option<Credential> {
        self.with_passwords(|passwords| passwords.get(origin).cloned())
    }

    pub(crate) fn remember(&self, origin: &str, credential: Credential) {
        self.with_passwords(|passwords| passwords.insert(origin.to_owned(), credential));
    }

    pub(crate) fn forget(&self, origin: &str) {
        self.with_passwords(|passwords| passwords.remove(origin));
    }

    fn with_passwords<Output>(
        &self,
        access: impl FnOnce(&mut BTreeMap<String, Credential>) -> Output,
    ) -> Output {
        let passwords = &self.0.passwords;
        access(&mut passwords.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests;
