pub(crate) use bracketed::respell_remotes;

use crate::{Environment, RemoteError, RemoteResult, socket::Address};
use bracketed::respell;
use bstr::{BStr, BString, ByteSlice};
use gix::{error::Message, url::Scheme};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode, percent_encode};
use std::{
    fmt,
    path::{self, Path, PathBuf},
};

mod bracketed;

/// What a path of a URL cannot hold as it is.
const ESCAPED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'~')
    .remove(b'-')
    .remove(b'.')
    .remove(b'_');

/// Where a remote repository is.
///
/// What it displays leaves out the password, and the user name of an HTTP URL as
/// well, because access tokens are written in either place.
#[derive(Clone, Eq, PartialEq)]
pub struct RemoteUrl(gix::Url);

impl RemoteUrl {
    /// Read a URL, an `scp`-like `user@host:path`, or a path.
    pub fn parse(text: impl AsRef<[u8]>) -> RemoteResult<Self> {
        let text = text.as_ref().trim().as_bstr();
        let respelled = respell(text).transpose()?;
        let text = respelled.as_deref().map(BStr::new).unwrap_or(text);
        gix::url::parse(text)
            .map(Self)
            .map_err(|error| RemoteError::InvalidUrl {
                url: without_user_info(text),
                reason: reason_alone(&error),
            })
    }

    pub(crate) fn inner(&self) -> &gix::Url {
        &self.0
    }

    pub(crate) fn scheme(&self) -> &Scheme {
        &self.0.scheme
    }

    /// The host, or an empty string where the URL has none.
    pub(crate) fn host(&self) -> &str {
        self.0.host_unbracketed().unwrap_or_default()
    }

    /// The URL as it is written to a configuration file.
    pub(crate) fn without_password(&self) -> BString {
        let mut url = self.0.clone();
        url.set_password(None);
        spelled(url)
    }

    /// The path of a repository on this machine. Only a `file://` URL has escapes.
    pub(crate) fn local_path(&self) -> PathBuf {
        let path = &self.0.path;
        let path: BString = if self.0.serialize_alternative_form {
            path.clone()
        } else {
            percent_decode(path).collect::<Vec<_>>().into()
        };
        PathBuf::from(path.to_os_str_lossy().into_owned())
    }

    /// The URL with a path that does not depend on the current directory.
    pub(crate) fn absolute(&self, environment: &Environment) -> RemoteResult<Self> {
        self.located(environment, |path| {
            path::absolute(path).map_err(|source| RemoteError::File {
                path: path.to_owned(),
                source,
            })
        })
    }

    /// The URL with a path that starts where git starts one in the configuration: at the working
    /// directory of the repository, or at the repository itself if it is bare.
    pub(crate) fn seen_from(
        &self,
        repository: &gix::Repository,
        environment: &Environment,
    ) -> RemoteResult<Self> {
        let start = repository.workdir().unwrap_or(repository.git_dir());
        self.located(environment, |path| Ok(start.join(path)))
    }

    /// The URL with a path that is absolute: below the home directory if it starts with `~/`, and
    /// where `locate` says otherwise.
    fn located(
        &self,
        environment: &Environment,
        locate: impl FnOnce(&Path) -> RemoteResult<PathBuf>,
    ) -> RemoteResult<Self> {
        let path = gix::path::from_bstr(&self.0.path)?;
        if *self.scheme() != Scheme::File || path.is_absolute() {
            return Ok(self.clone());
        }
        let path = match (path.strip_prefix("~"), environment.home()) {
            (Ok(below), Some(home)) => home.join(below),
            _ => locate(&path)?,
        };
        let mut url = self.0.clone();
        url.path = gix::path::into_bstr(path)?.into_owned();
        Ok(Self(url))
    }

    /// The URL with neither a user name nor a password.
    pub(crate) fn anonymous(&self) -> Self {
        let mut url = self.0.clone();
        url.set_user(None);
        url.set_password(None);
        Self(url)
    }

    pub(crate) fn address(&self) -> Address {
        Address {
            host: self.host().to_owned(),
            port: self.0.port_or_default().unwrap_or_default(),
        }
    }

    /// The scheme, the host and the port, which are what a password is for.
    pub(crate) fn origin(&self) -> String {
        format!("{}://{}", self.0.scheme, self.address())
    }

    /// The address that `relative` has when this repository refers to it. Only a
    /// path that starts with `./` or `../` is relative.
    pub(crate) fn join(&self, relative: &BStr) -> RemoteResult<Self> {
        if !relative.starts_with(b"./") && !relative.starts_with(b"../") {
            return Self::parse(relative);
        }
        let mut url = self.0.clone();
        url.path = join_path(url.path.as_bstr(), relative);
        Ok(Self(url))
    }
}

impl From<gix::Url> for RemoteUrl {
    fn from(url: gix::Url) -> Self {
        Self(url)
    }
}

impl fmt::Display for RemoteUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut url = self.0.clone();
        url.set_password(None);
        if matches!(url.scheme, Scheme::Http | Scheme::Https) {
            url.set_user(None);
        }
        write!(formatter, "{}", spelled(url))
    }
}

impl fmt::Debug for RemoteUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "RemoteUrl({self})")
    }
}

/// The text of a URL. The library leaves out the escapes of a path that starts at a home
/// directory, and would read another path from that.
fn spelled(mut url: gix::Url) -> BString {
    if !url.serialize_alternative_form && url.path.starts_with(b"~") {
        url.path = percent_encode(&url.path, ESCAPED).to_string().into();
    }
    url.to_bstring()
}

/// What an error says without the values that go with it, one of which is the URL
/// and the password in it.
fn reason_alone(error: &gix::Error) -> String {
    let messages = error
        .iter_errors()
        .filter_map(|error| error.downcast_ref::<Message>())
        .map(|message| message.message.as_ref());
    messages.collect::<Vec<_>>().join(": ")
}

/// The text of a URL that could not be read, which may still hold a password.
fn without_user_info(text: &BStr) -> String {
    let text = text.to_str_lossy();
    let Some((scheme, rest)) = text.split_once("://") else {
        return text.into_owned();
    };
    let authority = rest.split('/').next().unwrap_or(rest);
    match authority.rsplit_once('@') {
        Some((user_info, _)) => {
            let shown = rest.strip_prefix(user_info).unwrap_or_default();
            format!("{scheme}://{}", shown.trim_start_matches('@'))
        }
        None => text.into_owned(),
    }
}

fn join_path(base: &BStr, relative: &BStr) -> BString {
    let mut base = trim_slashes(base);
    let mut rest = relative.as_bytes();
    loop {
        if let Some(below) = rest.strip_prefix(b"./") {
            rest = below;
        } else if let Some(below) = rest.strip_prefix(b"../") {
            rest = below;
            base = base.rsplit_once_str("/").map(|(up, _)| up).unwrap_or(b"");
        } else {
            break;
        }
    }
    let mut joined = BString::from(base);
    joined.push(b'/');
    joined.extend_from_slice(trim_slashes(rest.as_bstr()));
    joined
}

fn trim_slashes(path: &BStr) -> &[u8] {
    path.trim_end_with(|character| character == '/')
}

/// The name of the directory that a clone of `url` goes into, as `git clone`
/// picks it: after the last part of the path, or after the host if there is no path. Nothing if
/// the URL has no name to take.
#[must_use]
pub fn target_directory_name(url: &str, bare: bool) -> Option<String> {
    let place = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let place = trim_end(place);
    let place = place.strip_suffix(".git").map(trim_end).unwrap_or(place);
    let host = place.split('/').next()?;
    let user = host.rsplit_once('@').map(|(user, _)| user);
    let place = user
        .and_then(|user| place.strip_prefix(user)?.strip_prefix('@'))
        .unwrap_or(place);
    let name = without_port(place).rsplit(['/', ':']).next()?.trim();
    if matches!(name, "" | "." | "..") {
        return None;
    }
    Some(if bare {
        format!("{name}.git")
    } else {
        name.to_owned()
    })
}

fn without_port(place: &str) -> &str {
    match place.rsplit_once(':') {
        Some((host, port))
            if !host.contains('/') && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            host
        }
        _ => place,
    }
}

fn trim_end(url: &str) -> &str {
    url.trim()
        .trim_end_matches(|character: char| character == '/' || character.is_whitespace())
}

#[cfg(test)]
mod tests;
