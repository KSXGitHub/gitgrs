//! Addresses such as `[git@example.com:2222]:/repo.git`, which git reads and the library does not.

use super::ESCAPED;
use crate::{RemoteError, RemoteResult};
use bstr::{BStr, ByteSlice};
use gix::config::File;
use percent_encoding::utf8_percent_encode;
use std::fmt;

#[cfg(test)]
mod tests;

struct Server<'a> {
    user: Option<&'a str>,
    host: &'a str,
    port: Option<u16>,
}

impl<'a> Server<'a> {
    /// Read what is between the brackets, and the user in front of them.
    fn parse(user: Option<&'a str>, text: &'a str) -> Self {
        let (inner_user, place) = match text.rsplit_once('@') {
            Some((user, place)) => (Some(user), place),
            None => (None, text),
        };
        // The address of a host has several colons, and no port beside them.
        let host_and_port = place.split_once(':').and_then(|(host, port)| {
            let port = port.parse().ok()?;
            Some((host, port))
        });
        Self {
            user: user.or(inner_user),
            host: host_and_port.map(|(host, _)| host).unwrap_or(place),
            port: host_and_port.map(|(_, port)| port),
        }
    }

    fn is_plain(&self) -> bool {
        self.port.is_none() && !self.host.contains(':')
    }
}

impl fmt::Display for Server<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(user) = self.user {
            write!(formatter, "{user}@")?;
        }
        match self.host {
            host if host.contains(':') => write!(formatter, "[{host}]")?,
            host => write!(formatter, "{host}")?,
        }
        match self.port {
            Some(port) => write!(formatter, ":{port}"),
            None => Ok(()),
        }
    }
}

/// Write an address with brackets in a way that the library reads, and that means the same.
/// Nothing if there are no brackets, or if the library knows how to read them.
pub(super) fn respell(text: &BStr) -> Option<RemoteResult<String>> {
    let text = text.to_str().ok().filter(|text| !text.contains("://"))?;
    let (user, rest) = text.split_once('[')?;
    let user = match user {
        "" => None,
        user => Some(
            user.strip_suffix('@')
                .filter(|user| !user.contains(['/', ':']))?,
        ),
    };
    let (server, path) = rest.split_once("]:").filter(|(_, path)| !path.is_empty())?;
    let server = Server::parse(user, server);
    if server.user.is_none() && server.port.is_none() && server.host.contains(':') {
        return None;
    }
    let escaped = utf8_percent_encode(path, ESCAPED);
    Some(if server.is_plain() {
        Ok(format!("{server}:{path}"))
    } else if path.starts_with('/') {
        Ok(format!("ssh://{server}{escaped}"))
    } else if path.starts_with('~') {
        Ok(format!("ssh://{server}/{escaped}"))
    } else {
        Err(RemoteError::RelativeAddress {
            address: text.to_owned(),
            from_root: format!("ssh://{server}/{escaped}"),
            from_home: format!("ssh://{server}/~/{escaped}"),
        })
    })
}

/// Respell the addresses of the remotes in the configuration of `repository`. Its file stays as
/// it is.
pub(crate) fn respell_remotes(repository: &mut gix::Repository) -> RemoteResult<()> {
    let names = repository.remote_names();
    let mut is_changed = false;
    let mut config = repository.config_snapshot_mut();
    for name in &names {
        for key in ["url", "pushurl"] {
            is_changed |= respell_values(&mut config, name.as_bstr(), key)?;
        }
    }
    if is_changed {
        config.commit()?;
    } else {
        config.forget();
    }
    Ok(())
}

/// Returns whether there was anything to change.
fn respell_values(config: &mut File, remote: &BStr, key: &str) -> RemoteResult<bool> {
    let Ok(mut addresses) = config.raw_values_mut_by("remote", Some(remote), key) else {
        return Ok(false);
    };
    let mut is_changed = false;
    for (position, address) in addresses.get()?.into_iter().enumerate() {
        if let Some(Ok(respelled)) = respell(address.as_bstr()) {
            addresses.set_at(position, respelled.as_str())?;
            is_changed = true;
        }
    }
    Ok(is_changed)
}
