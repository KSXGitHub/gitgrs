use crate::{
    Environment, RemoteResult,
    fetch::{find_remote, url_of},
    ssh::host_of,
};
use bstr::ByteSlice;
use gitgrs_git::{RemoteName, Repository};
use gix::url::Scheme;
use percent_encoding::percent_decode;

/// Where the website of a server would have a repository that is fetched from there.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostedRepository {
    /// Whether the website is asked through HTTPS.
    pub is_encrypted: bool,
    pub host: String,
    /// The port of the website, if the URL says it.
    pub port: Option<u16>,
    pub path: String,
}

/// Find out which server has the repository of a remote, after `insteadOf` and, for SSH, the
/// `HostName` of the configuration. Nothing for a repository that is on no server.
pub fn hosted_repository(
    repository: &Repository,
    remote: &RemoteName,
    environment: &Environment,
) -> RemoteResult<Option<HostedRepository>> {
    let local = repository.local();
    let url = url_of(&find_remote(&local, remote)?, remote)?;
    let (is_encrypted, host, port) = match url.scheme() {
        Scheme::Http | Scheme::Https => {
            let is_encrypted = *url.scheme() == Scheme::Https;
            (is_encrypted, url.host().to_owned(), url.inner().port)
        }
        // The port is the one of the other protocol.
        Scheme::Ssh => (true, host_of(&url, environment), None),
        Scheme::Git => (true, url.host().to_owned(), None),
        _ => return Ok(None),
    };
    let path: Vec<u8> = percent_decode(&url.inner().path).collect();
    Ok(Some(HostedRepository {
        is_encrypted,
        host,
        port,
        path: path.to_str_lossy().into_owned(),
    }))
}

#[cfg(test)]
mod tests;
