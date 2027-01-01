use super::{
    Credential, PasswordRequest,
    helper::{HelperAnswer, Helpers},
};
use crate::{Environment, RemoteError, RemoteResult, RemoteUrl, Session, credentials::Secret};
use gix::credentials::helper::NextAction;

/// The passwords to try on one server, in order: the one in the URL, one from
/// the user's credential helpers, one that was accepted earlier, and then the
/// user's answers for as long as the user gives them.
pub(crate) struct Passwords {
    url: RemoteUrl,
    helpers: Helpers,
    next: Source,
    /// The user name of the credential that the server refused last.
    refused_user: Option<String>,
}

/// A credential to try.
#[derive(Clone)]
pub(crate) struct Offer {
    pub credential: Credential,
    source: Source,
    receipt: Option<NextAction>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Source {
    Url,
    Helpers,
    Memory,
    User,
}

impl Passwords {
    pub(crate) fn new(
        repository: &gix::Repository,
        environment: &Environment,
        url: RemoteUrl,
    ) -> RemoteResult<Self> {
        Ok(Self {
            helpers: Helpers::configured(repository, environment, &url)?,
            url,
            next: Source::Url,
            refused_user: None,
        })
    }

    /// The next credential to try. It fails when the user gives up.
    pub(crate) fn next(&mut self, session: &Session) -> RemoteResult<Offer> {
        loop {
            session.check_cancelled()?;
            let source = self.next;
            let offer = match source {
                Source::Url => self.offer_of_url(),
                Source::Helpers => self.offer_of_helpers(session)?,
                Source::Memory => self.offer_of_memory(session),
                Source::User => Some(self.offer_of_user(session)?),
            };
            self.next = match source {
                Source::Url => Source::Helpers,
                Source::Helpers => Source::Memory,
                Source::Memory | Source::User => Source::User,
            };
            if let Some(offer) = offer {
                return Ok(offer);
            }
        }
    }

    /// Keep a credential that the server accepted.
    pub(crate) fn accept(&self, session: &Session, offer: Offer) -> RemoteResult<()> {
        match offer.source {
            Source::Url | Source::Memory => Ok(()),
            Source::Helpers => offer
                .receipt
                .map(|receipt| self.helpers.store(&session.cancel, receipt))
                .unwrap_or(Ok(())),
            Source::User => {
                let receipt = self.helpers.receipt(&offer.credential);
                session.credentials.remember(&self.key(), offer.credential);
                self.helpers.store(&session.cancel, receipt)
            }
        }
    }

    /// Drop a credential that the server refused.
    pub(crate) fn refuse(&mut self, session: &Session, offer: Offer) -> RemoteResult<()> {
        self.refused_user = Some(offer.credential.user);
        match offer.source {
            Source::Url | Source::User => Ok(()),
            Source::Helpers => offer
                .receipt
                .map(|receipt| self.helpers.erase(&session.cancel, receipt))
                .unwrap_or(Ok(())),
            Source::Memory => {
                session.credentials.forget(&self.key());
                Ok(())
            }
        }
    }

    fn key(&self) -> String {
        let user = self.url.inner().user().unwrap_or_default();
        format!("{user}@{}", self.url.origin())
    }

    fn offer_of_url(&self) -> Option<Offer> {
        let url = self.url.inner();
        Some(Offer {
            credential: Credential {
                user: url.user()?.to_owned(),
                password: Secret::new(url.password()?),
            },
            source: Source::Url,
            receipt: None,
        })
    }

    fn offer_of_helpers(&self, session: &Session) -> RemoteResult<Option<Offer>> {
        match self.helpers.ask(&session.cancel)? {
            HelperAnswer::Credential {
                credential,
                receipt,
            } => Ok(Some(Offer {
                credential,
                source: Source::Helpers,
                receipt: Some(receipt),
            })),
            HelperAnswer::Nothing => Ok(None),
            HelperAnswer::Quit => Err(gave_up(&self.url, self.refused_user.is_some())),
        }
    }

    fn offer_of_memory(&self, session: &Session) -> Option<Offer> {
        session
            .credentials
            .recall(&self.key())
            .map(|credential| Offer {
                credential,
                source: Source::Memory,
                receipt: None,
            })
    }

    fn offer_of_user(&self, session: &Session) -> RemoteResult<Offer> {
        let refused = self.refused_user.is_some();
        let refused_user = self.refused_user.as_deref();
        let user = refused_user
            .filter(|user| !user.is_empty())
            .or_else(|| self.helpers.user());
        let request = PasswordRequest {
            url: self.url.anonymous(),
            user: user.map(str::to_owned),
            question: None,
            refused,
        };
        let answer = session.credentials.prompt().user_password(&request);
        session.check_cancelled()?;
        answer
            .map(|credential| Offer {
                credential,
                source: Source::User,
                receipt: None,
            })
            .ok_or_else(|| gave_up(&self.url, refused))
    }
}

/// What happened when the user or a helper gave up, after a server that had refused
/// some credential or none.
pub(crate) fn gave_up(url: &RemoteUrl, refused: bool) -> RemoteError {
    let url = url.to_string();
    if refused {
        RemoteError::AuthenticationFailed { url }
    } else {
        RemoteError::AuthenticationCancelled { url }
    }
}
