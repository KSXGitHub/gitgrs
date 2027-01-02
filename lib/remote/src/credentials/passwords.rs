use super::{
    Credential, PasswordAnswer, PasswordRefusal, PasswordRequest,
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
    next: Step,
    /// The user name of the credential that the server refused last, and why.
    refused: Option<(String, PasswordRefusal)>,
}

/// Where to look for the next password.
#[derive(Clone, Copy)]
enum Step {
    Url,
    Helpers,
    Memory,
    User,
}

/// A credential to try.
#[derive(Clone)]
pub(crate) struct Offer {
    pub credential: Credential,
    source: Source,
}

#[derive(Clone)]
enum Source {
    Url,
    Helper(NextAction),
    Memory,
    User { is_remembered: bool },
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
            next: Step::Url,
            refused: None,
        })
    }

    /// The next credential to try. It fails when the user gives up.
    pub(crate) fn next(&mut self, session: &Session) -> RemoteResult<Offer> {
        loop {
            session.check_cancelled()?;
            let (offer, next) = match self.next {
                Step::Url => (self.offer_of_url(), Step::Helpers),
                Step::Helpers => (self.offer_of_helpers(session)?, Step::Memory),
                Step::Memory => (self.offer_of_memory(session), Step::User),
                Step::User => (Some(self.offer_of_user(session)?), Step::User),
            };
            self.next = next;
            if let Some(offer) = offer {
                return Ok(offer);
            }
        }
    }

    /// Ask the user for another credential than `denied`, whose account may not do something.
    /// Nothing if the user gives up, or has just given that one, so that the questions end.
    pub(crate) fn after_denial(
        &mut self,
        session: &Session,
        denied: &Offer,
    ) -> RemoteResult<Option<Offer>> {
        if let Source::User { .. } = denied.source {
            return Ok(None);
        }
        self.next = Step::User;
        let user = denied.credential.user.clone();
        self.refused = Some((user, PasswordRefusal::NotAllowed));
        match self.offer_of_user(session) {
            Ok(offer) => Ok(Some(offer)),
            Err(RemoteError::AuthenticationFailed { .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Keep a credential that the server accepted.
    pub(crate) fn accept(&self, session: &Session, offer: Offer) -> RemoteResult<()> {
        let Offer { credential, source } = offer;
        match source {
            Source::Url | Source::Memory => Ok(()),
            Source::Helper(receipt) => self.helpers.store(&session.cancel, receipt),
            Source::User { is_remembered } => {
                let receipt = self.helpers.receipt(&credential);
                let answer = PasswordAnswer {
                    credential,
                    is_remembered,
                };
                session.credentials.keep(self.key(), answer);
                if is_remembered {
                    self.helpers.store(&session.cancel, receipt)?;
                }
                Ok(())
            }
        }
    }

    /// Drop a credential that the server refused.
    pub(crate) fn refuse(&mut self, session: &Session, offer: Offer) -> RemoteResult<()> {
        self.refused = Some((offer.credential.user, PasswordRefusal::Wrong));
        match offer.source {
            Source::Url | Source::User { .. } => Ok(()),
            Source::Helper(receipt) => self.helpers.erase(&session.cancel, receipt),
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
        })
    }

    fn offer_of_helpers(&self, session: &Session) -> RemoteResult<Option<Offer>> {
        match self.helpers.ask(&session.cancel)? {
            HelperAnswer::Credential {
                credential,
                receipt,
            } => Ok(Some(Offer {
                credential,
                source: Source::Helper(receipt),
            })),
            HelperAnswer::Nothing => Ok(None),
            HelperAnswer::Quit => Err(gave_up(&self.url, self.refused.is_some())),
        }
    }

    fn offer_of_memory(&self, session: &Session) -> Option<Offer> {
        session
            .credentials
            .recall(&self.key())
            .map(|credential| Offer {
                credential,
                source: Source::Memory,
            })
    }

    fn offer_of_user(&self, session: &Session) -> RemoteResult<Offer> {
        let (refused_user, refusal) = self.refused.clone().unzip();
        let user = refused_user
            .as_deref()
            .filter(|user| !user.is_empty())
            .or_else(|| self.helpers.user());
        let request = PasswordRequest {
            url: self.url.anonymous(),
            user: user.map(str::to_owned),
            question: None,
            refusal,
            has_helper: self.helpers.are_configured(),
        };
        let answer = session.credentials.prompt().user_password(&request);
        session.check_cancelled()?;
        let PasswordAnswer {
            credential,
            is_remembered,
        } = answer.ok_or_else(|| gave_up(&self.url, refusal.is_some()))?;
        Ok(Offer {
            credential,
            source: Source::User { is_remembered },
        })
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
