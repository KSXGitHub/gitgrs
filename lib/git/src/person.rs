use crate::{GitResult, Repository};
use bstr::{BString, ByteSlice};
use derive_more::{Display, Error};
use gitgrs_host::{Clock, EnvVar, Host};
use gix::date::Time;
use std::{cmp::Ordering, time::UNIX_EPOCH};

/// An instant, and the offset from UTC of the clock that recorded it.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Timestamp {
    pub seconds: i64,
    pub offset_seconds: i32,
}

impl Timestamp {
    /// The current instant on a clock that is `offset_seconds` ahead of UTC.
    #[must_use]
    pub fn now(offset_seconds: i32) -> Self {
        Self::now_on::<Host>(offset_seconds)
    }

    fn now_on<Sys: Clock>(offset_seconds: i32) -> Self {
        let elapsed = Sys::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let seconds = elapsed.as_secs().try_into().unwrap_or(i64::MAX);
        Self {
            seconds,
            offset_seconds,
        }
    }

    /// The current instant on this computer's clock.
    #[must_use]
    pub fn now_here() -> Self {
        Self::now(Time::now_local_or_utc().offset)
    }

    #[must_use]
    pub fn time(self) -> Time {
        Time {
            seconds: self.seconds,
            offset: self.offset_seconds,
        }
    }
}

impl From<Time> for Timestamp {
    fn from(time: Time) -> Self {
        Self {
            seconds: time.seconds,
            offset_seconds: time.offset,
        }
    }
}

/// The order of the instants, whatever the clocks. The offset only breaks a tie.
impl Ord for Timestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |timestamp: &Self| (timestamp.seconds, timestamp.offset_seconds);
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Timestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug, Default, Display, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[display("{name} <{email}>")]
pub struct Identity {
    pub name: BString,
    pub email: BString,
}

/// Who did something to a commit or a tag, and when.
#[derive(Clone, Debug, Default, Display, Eq, Hash, PartialEq)]
#[display("{identity}")]
pub struct Signature {
    pub identity: Identity,
    pub timestamp: Timestamp,
}

impl From<gix::actor::SignatureRef<'_>> for Signature {
    fn from(signature: gix::actor::SignatureRef<'_>) -> Self {
        let signature = signature.trim();
        Self {
            identity: Identity {
                name: signature.name.into(),
                email: signature.email.into(),
            },
            // A commit that another tool wrote can hold a date git cannot read.
            timestamp: signature.time().map(Timestamp::from).unwrap_or_default(),
        }
    }
}

impl From<&Signature> for gix::actor::Signature {
    fn from(signature: &Signature) -> Self {
        Self {
            name: signature.identity.name.clone(),
            email: signature.identity.email.clone(),
            time: signature.timestamp.time(),
        }
    }
}

/// Which of a commit's two signatures a configured identity is for.
#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
pub enum Role {
    #[display("author")]
    Author,
    #[display("committer")]
    Committer,
}

/// The configuration names nobody to sign with.
#[derive(Clone, Copy, Debug, Display, Eq, Error, PartialEq)]
#[display("the {role} has no {}", missing_part(*has_name, *has_email))]
pub struct MissingIdentity {
    pub role: Role,
    pub has_name: bool,
    pub has_email: bool,
}

fn missing_part(has_name: bool, has_email: bool) -> &'static str {
    match (has_name, has_email) {
        (true, _) => "e-mail address",
        (false, true) => "name",
        (false, false) => "name and no e-mail address",
    }
}

impl Repository {
    /// The configured author or committer, as of now.
    pub fn signature(&self, role: Role) -> GitResult<Result<Signature, MissingIdentity>> {
        self.signature_on::<Host>(role)
    }

    fn signature_on<Sys: Clock + EnvVar>(
        &self,
        role: Role,
    ) -> GitResult<Result<Signature, MissingIdentity>> {
        let local = self.local();
        let (configured, date_variable) = match role {
            Role::Author => (local.author(), "GIT_AUTHOR_DATE"),
            Role::Committer => (local.committer(), "GIT_COMMITTER_DATE"),
        };
        let signature = configured
            .transpose()?
            .map(Signature::from)
            .unwrap_or_default();
        let missing = MissingIdentity {
            role,
            has_name: !signature.identity.name.trim().is_empty(),
            has_email: !signature.identity.email.trim().is_empty(),
        };
        if !(missing.has_name && missing.has_email) {
            return Ok(Err(missing));
        }
        // The library reads the clock once, when it opens the repository.
        let timestamp = if Sys::var_os(date_variable).is_some() {
            signature.timestamp
        } else {
            Timestamp::now_on::<Sys>(Time::now_local_or_utc().offset)
        };
        Ok(Ok(Signature {
            timestamp,
            ..signature
        }))
    }
}

#[cfg(test)]
mod tests;
