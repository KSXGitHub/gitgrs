use crate::{
    RemoteResult, RemoteUrl, Session,
    socket::{Address, Socket, connection_error},
};
use gix_transport::{
    Protocol,
    client::{
        blocking_io::Transport,
        git::{ConnectMode, blocking_io::Connection},
    },
};

const DEFAULT_PORT: u16 = 9418;

/// Connect to a `git daemon`.
pub(crate) fn connect(
    url: &RemoteUrl,
    version: Protocol,
    session: &Session,
) -> RemoteResult<Box<dyn Transport>> {
    let inner = url.inner();
    let address = Address {
        host: url.host().to_owned(),
        port: inner.port.unwrap_or(DEFAULT_PORT),
    };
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

/// The path as the daemon takes it, which always starts with a slash.
fn daemon_path(url: &RemoteUrl) -> bstr::BString {
    let path = &url.inner().path;
    if path.starts_with(b"/") {
        return path.clone();
    }
    let mut absolute = bstr::BString::from("/");
    absolute.extend_from_slice(path);
    absolute
}
