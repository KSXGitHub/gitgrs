use crate::{
    RemoteResult, RemoteUrl, Session,
    socket::{Socket, connection_error},
};
use gix_transport::{
    Protocol,
    client::{
        blocking_io::Transport,
        git::{ConnectMode, blocking_io::Connection},
    },
};

/// Connect to a `git daemon`.
pub(crate) fn connect(
    url: &RemoteUrl,
    version: Protocol,
    session: &Session,
) -> RemoteResult<Box<dyn Transport>> {
    let inner = url.inner();
    let address = url.address();
    let writer = Socket::connect(&address, &session.cancel)?;
    let reader = writer
        .try_clone()
        .map_err(|source| connection_error(&address, source))?;
    let virtual_host = inner.host().map(|host| (host.to_owned(), inner.port));
    let connection = Connection::new(
        reader,
        writer,
        version,
        daemon_path(url),
        virtual_host,
        ConnectMode::Daemon,
        false,
    );
    Ok(Box::new(connection))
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
