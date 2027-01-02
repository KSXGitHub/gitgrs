//! Whose account a commit belongs to, according to the forge that has the repository.
//!
//! A forge knows that from the hash of the commit, so that [`Forges::ask`] sends no e-mail
//! address. Only [`Forges::search`] sends one, and only to github.com. Nothing that could sign
//! the user in is ever sent. Every question blocks until the forge answers or a time limit is
//! over.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use account::{Account, Login};
pub use error::AskError;
pub use place::Place;

use client::Client;
use gitgrs_text::is_mail_address;
use kind::Kind;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

mod account;
mod client;
mod error;
mod gitea;
mod github;
mod gitlab;
mod kind;
mod place;

/// What somebody did to a commit.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Role {
    Author,
    Committer,
}

/// Whose account a commit belongs to.
#[derive(Clone, Copy, Debug)]
pub struct Question<'question> {
    pub place: &'question Place,
    /// The hash of the commit, in hexadecimal digits.
    pub commit: &'question str,
    pub role: Role,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    Account(Account),
    /// The address in the commit belongs to no account.
    Nobody,
    /// The forge has the repository, but not the commit.
    NoCommit,
    /// The forge has no such repository, or shows it only to people who sign in.
    NoRepository,
    /// The forge tells only who the author is.
    AuthorsOnly,
}

/// Asks the forges, and remembers which kind each of them is.
#[derive(Clone, Debug)]
pub struct Forges {
    kinds: Arc<Mutex<HashMap<String, Kind>>>,
    /// The server that answers programs for github.com.
    github: Arc<str>,
}

impl Default for Forges {
    fn default() -> Self {
        Self::with_github("https://api.github.com")
    }
}

static SHARED: LazyLock<Forges> = LazyLock::new(Forges::default);

impl Forges {
    /// The one that every window uses.
    #[must_use]
    pub fn shared() -> Self {
        SHARED.clone()
    }

    /// Ask another server in the place of github.com, which is for tests.
    #[must_use]
    pub fn with_github(origin: &str) -> Self {
        Self {
            kinds: Arc::default(),
            github: origin.into(),
        }
    }

    /// Whether [`Self::search`] can find anything for a repository there.
    #[must_use]
    pub fn can_search(place: &Place) -> bool {
        Kind::known(place) == Some(Kind::GitHub)
    }

    /// Look for a public commit on github.com by the e-mail address of its author. This sends
    /// the address, so that it is only for one that GitHub has already. Nothing is sent for
    /// another forge, or for what is more or less than one address. Nothing is returned if
    /// nothing was sent, or if GitHub does not let the search be done.
    ///
    /// # Errors
    ///
    /// If GitHub cannot be reached, or has answered too many questions.
    pub fn search(
        &self,
        place: &Place,
        email: &str,
        is_cancelled: impl Fn() -> bool,
    ) -> Result<Option<Answer>, AskError> {
        if !Self::can_search(place) || !is_mail_address(email) {
            return Ok(None);
        }
        let client = Client::new(&is_cancelled);
        github::search(place, email, &self.github, &client)
    }

    /// Ask a forge. `is_cancelled` is looked at before each request.
    ///
    /// # Errors
    ///
    /// If the forge cannot be reached, does not answer, or is of a kind that is not known.
    pub fn ask(
        &self,
        question: Question<'_>,
        is_cancelled: impl Fn() -> bool,
    ) -> Result<Answer, AskError> {
        let client = Client::new(&is_cancelled);
        match self.kind(question.place, &client)? {
            Kind::GitHub => github::ask(question, &self.github, &client),
            Kind::GitLab => gitlab::ask(question, &client),
            Kind::Gitea => gitea::ask(question, &client),
        }
    }

    fn kind(&self, place: &Place, client: &Client<'_>) -> Result<Kind, AskError> {
        if let Some(kind) = Kind::known(place) {
            return Ok(kind);
        }
        let origin = place.origin();
        let known = self.kinds.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kind) = known.get(&origin) {
            return Ok(*kind);
        }
        // Other forges can be asked in the meantime.
        drop(known);
        let kind = Kind::find(place, client)?;
        let mut known = self.kinds.lock().unwrap_or_else(PoisonError::into_inner);
        known.insert(origin, kind);
        Ok(kind)
    }
}
