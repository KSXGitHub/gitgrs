use crate::{
    HookRunner, RemoteError, RemoteResult, RemoteUrl, Session, daemon, http, local,
    session::FailureSlot, ssh,
};
use gix::{bstr::ByteSlice, url::Scheme};
use gix_transport::{Protocol, Service, client::blocking_io::Transport};
use std::sync::Arc;

/// A connection that the protocol library can use.
pub(crate) struct Link {
    pub transport: Box<dyn Transport>,
    pub failures: FailureSlot,
}

/// What a connection is for.
#[derive(Clone)]
pub(crate) enum Purpose {
    Fetch,
    Push {
        /// Runs the hooks of the other repository if it is on this machine.
        hooks: Option<Arc<dyn HookRunner>>,
    },
}

impl Purpose {
    pub(crate) fn service(&self) -> Service {
        match self {
            Self::Fetch => Service::UploadPack,
            Self::Push { .. } => Service::ReceivePack,
        }
    }
}

/// Who chose the URL of a repository.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChosenBy {
    User,
    /// Another repository, as the URL of its submodule.
    Repository,
}

/// Connect to the repository at `url` in order to fetch from it or to push to it.
pub(crate) fn connect(
    repository: &gix::Repository,
    url: &RemoteUrl,
    purpose: &Purpose,
    session: &Session,
) -> RemoteResult<Link> {
    let failures = FailureSlot::default();
    let version = match purpose {
        Purpose::Fetch => Protocol::V2,
        Purpose::Push { .. } => Protocol::V0,
    };
    let transport = match url.scheme() {
        Scheme::Http | Scheme::Https => http::connect(repository, url, version, session, &failures),
        Scheme::Ssh => ssh::connect(repository, url, purpose.service(), session, &failures),
        Scheme::Git => daemon::connect(url, version, session, &failures),
        Scheme::File => local::connect(repository, url, purpose, session, &failures),
        scheme => Err(RemoteError::UnsupportedScheme {
            url: url.to_string(),
            scheme: scheme.as_str().to_owned(),
        }),
    }?;
    Ok(Link {
        transport,
        failures,
    })
}

/// Fail if `protocol.<scheme>.allow` forbids the URL. Without any configuration,
/// a repository cannot make this one read from a local path.
pub(crate) fn check_allowed(
    repository: &gix::Repository,
    url: &RemoteUrl,
    chosen_by: ChosenBy,
) -> RemoteResult<()> {
    let config = repository.config_snapshot();
    let scheme = url.scheme().as_str();
    let policy = config
        .string(&format!("protocol.{scheme}.allow"))
        .or_else(|| config.string("protocol.allow"));
    let allowed = match policy.as_ref().map(|policy| policy.as_bytes()) {
        Some(b"always") => true,
        Some(b"never") => false,
        Some(b"user") => chosen_by == ChosenBy::User,
        _ => chosen_by == ChosenBy::User || *url.scheme() != Scheme::File,
    };
    if allowed {
        return Ok(());
    }
    Err(RemoteError::ForbiddenScheme {
        url: url.to_string(),
        scheme: scheme.to_owned(),
    })
}

#[cfg(test)]
mod tests;
