use crate::{GitResult, Repository};
use bstr::{BStr, BString, ByteSlice};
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
#[display("the {role} has no {part}")]
pub struct MissingIdentity {
    pub role: Role,
    pub part: MissingPart,
}

/// What an identity lacks.
#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
pub enum MissingPart {
    #[display("name")]
    Name,
    #[display("e-mail address")]
    Email,
    #[display("name and no e-mail address")]
    Both,
}

impl MissingPart {
    /// Nothing for an identity that is complete.
    fn of(identity: &Identity) -> Option<Self> {
        let is_blank = |text: &BString| text.trim().is_empty();
        match (is_blank(&identity.name), is_blank(&identity.email)) {
            (false, false) => None,
            (true, false) => Some(Self::Name),
            (false, true) => Some(Self::Email),
            (true, true) => Some(Self::Both),
        }
    }
}

/// Whether git leaves a character out at the start and at the end of a name or an address.
fn is_marginal(character: char) -> bool {
    character <= ' ' || r#",:;"\'"#.contains(character)
}

/// A configured name or address as git writes it to a commit. The characters `<` and `>` and
/// the end of a line separate the parts of a signature there, so git leaves them out.
fn cleaned(configured: &BStr) -> BString {
    let bytes = configured.iter().copied();
    let kept: BString = bytes.filter(|byte| !b"<>\n".contains(byte)).collect();
    kept.trim_with(is_marginal).into()
}

/// Replace the configured names and addresses in memory by what git writes for them. The
/// library fails to write a commit or a log with a name that holds the characters that git
/// leaves out. What [`Repository::local`] returns has the replaced names already.
pub fn clean_identities(local: &mut gix::Repository) {
    let mut settings = Vec::new();
    for (section, person) in [("author", local.author()), ("committer", local.committer())] {
        let Some(Ok(person)) = person else { continue };
        for (key, value) in [("name", person.name), ("email", person.email)] {
            let cleaned = cleaned(value);
            if cleaned != value {
                settings.push((format!("{section}.{key}"), cleaned));
            }
        }
    }
    if settings.is_empty() {
        return;
    }
    let mut config = local.config_snapshot_mut();
    for (key, value) in settings {
        // If this fails, writing a commit or a log fails later, and that error is shown.
        let _ = config.set_raw_value(key.as_str(), value.as_bstr());
    }
}

/// The configured parts of an identity that lacks a name or an address. The library returns
/// nothing for such an identity.
fn incomplete(local: &gix::Repository, role: Role) -> Identity {
    let config = local.config_snapshot();
    let first = |keys: [String; 3]| {
        let value = keys.iter().find_map(|key| config.string(key));
        value.unwrap_or_default()
    };
    let name_of = |part: &str| {
        [
            format!("{role}.{part}"),
            format!("user.{part}"),
            format!("gitoxide.user.{part}Fallback"),
        ]
    };
    Identity {
        name: first(name_of("name")),
        email: first(name_of("email")),
    }
}

/// The configured identity, which may lack a name or an address. Its timestamp is not the
/// current one, because the library reads the clock once, when it opens the repository.
fn configured(local: &gix::Repository, role: Role) -> GitResult<Signature> {
    let configured = match role {
        Role::Author => local.author(),
        Role::Committer => local.committer(),
    };
    Ok(match configured.transpose()? {
        Some(signature) => signature.into(),
        None => Signature {
            identity: incomplete(local, role),
            ..Signature::default()
        },
    })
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
        let signature = configured(&local, role)?;
        if let Some(part) = MissingPart::of(&signature.identity) {
            return Ok(Err(MissingIdentity { role, part }));
        }
        let date_variable = match role {
            Role::Author => "GIT_AUTHOR_DATE",
            Role::Committer => "GIT_COMMITTER_DATE",
        };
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
