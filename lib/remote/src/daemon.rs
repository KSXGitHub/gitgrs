use crate::{
    RemoteResult, RemoteUrl, Session,
    session::FailureSlot,
    socket::{Attributed, Socket, connection_error},
};
use gix_transport::{
    Protocol,
    client::{
        blocking_io::Transport,
        git::{ConnectMode, blocking_io::Connection},
    },
};
use std::io::{Read, Write};

/// Connect to a `git daemon`.
pub(crate) fn connect(
    url: &RemoteUrl,
    version: Protocol,
    session: &Session,
    failures: &FailureSlot,
) -> RemoteResult<Box<dyn Transport>> {
    let address = url.address();
    let writer = Socket::connect(&address, &session.cancel)?;
    let reader = writer
        .try_clone()
        .map_err(|source| connection_error(&address, source))?;
    Ok(Box::new(connection(url, version, failures, reader, writer)))
}

fn connection<Reader: Read, Writer: Write>(
    url: &RemoteUrl,
    version: Protocol,
    failures: &FailureSlot,
    reader: Reader,
    writer: Writer,
) -> Connection<Attributed<Reader>, Attributed<Writer>> {
    let inner = url.inner();
    let virtual_host = inner.host().map(|host| (host.to_owned(), inner.port));
    Connection::new(
        Attributed {
            stream: reader,
            address: url.address(),
            failures: failures.clone(),
        },
        Attributed {
            stream: writer,
            address: url.address(),
            failures: failures.clone(),
        },
        version,
        daemon_path(url),
        virtual_host,
        ConnectMode::Daemon,
        false,
    )
}

/// The path as the daemon takes it. The URL has no slash in front of the home
/// directory of a user.
fn daemon_path(url: &RemoteUrl) -> bstr::BString {
    let path = &url.inner().path;
    if path.starts_with(b"/") {
        return path.clone();
    }
    let mut absolute = bstr::BString::from("/");
    absolute.extend_from_slice(path);
    absolute
}

#[cfg(test)]
mod tests;
