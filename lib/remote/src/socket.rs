use crate::{
    RemoteError, RemoteResult,
    interruptible::{POLL_INTERVAL, interruptible},
    session::FailureSlot,
};
use derive_more::Display;
use gitgrs_worker::Cancel;
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

const CONNECT_LIMIT: Duration = Duration::from_secs(30);

/// How long a server may stay silent. A server that prepares a large pack sends
/// progress, and git's own keeps the connection alive with empty packets.
pub(crate) const SILENCE_LIMIT: Duration = Duration::from_mins(5);

/// A host and a port.
#[derive(Clone, Debug, Display, Eq, PartialEq)]
#[display("{host}:{port}")]
pub(crate) struct Address {
    pub host: String,
    pub port: u16,
}

/// A TCP connection whose reads and writes end when the operation is cancelled
/// or the other side stays silent for too long.
#[derive(Debug)]
pub(crate) struct Socket {
    stream: TcpStream,
    cancel: Cancel,
}

impl Socket {
    /// Connect to the first address of the host that answers.
    pub(crate) fn connect(address: &Address, cancel: &Cancel) -> RemoteResult<Self> {
        let target = address.clone();
        let stream = interruptible(cancel, move || {
            let candidates = resolve(&target)?;
            connect_to_any(&candidates).map_err(|source| connection_error(&target, source))
        })??;
        Self::new(stream, cancel).map_err(|source| connection_error(address, source))
    }

    pub(crate) fn new(stream: TcpStream, cancel: &Cancel) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(POLL_INTERVAL))?;
        stream.set_write_timeout(Some(POLL_INTERVAL))?;
        Ok(Self {
            stream,
            cancel: cancel.clone(),
        })
    }

    pub(crate) fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            stream: self.stream.try_clone()?,
            cancel: self.cancel.clone(),
        })
    }

    pub(crate) fn into_stream(self) -> TcpStream {
        self.stream
    }

    /// Whether the connection is open and nothing was received that nobody read.
    pub(crate) fn is_idle(&self) -> bool {
        let received = self
            .stream
            .set_nonblocking(true)
            .and_then(|()| self.stream.peek(&mut [0]));
        let restored = self.stream.set_nonblocking(false);
        restored.is_ok() && received.is_err_and(|error| error.kind() == ErrorKind::WouldBlock)
    }

    pub(crate) fn read_within(&mut self, limit: Duration, buffer: &mut [u8]) -> io::Result<usize> {
        patiently(&self.cancel, limit, || self.stream.read(buffer))
    }
}

impl Read for Socket {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_within(SILENCE_LIMIT, buffer)
    }
}

impl Write for Socket {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        patiently(&self.cancel, SILENCE_LIMIT, || self.stream.write(buffer))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// A stream from or to a server, which records that the server stopped answering. What
/// the libraries make of that does not name the server.
pub(crate) struct Attributed<Stream> {
    pub stream: Stream,
    pub address: Address,
    pub failures: FailureSlot,
}

impl<Stream> Attributed<Stream> {
    fn attribute(&self, error: io::Error) -> io::Error {
        if error.kind() != ErrorKind::TimedOut {
            return error;
        }
        self.failures.record(connection_error(&self.address, error))
    }
}

impl<Stream: Read> Read for Attributed<Stream> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let outcome = self.stream.read(buffer);
        outcome.map_err(|error| self.attribute(error))
    }
}

impl<Stream: Write> Write for Attributed<Stream> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let outcome = self.stream.write(buffer);
        outcome.map_err(|error| self.attribute(error))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// Repeat a transfer through a stream, which gives up after [`POLL_INTERVAL`],
/// until something happens.
pub(crate) fn patiently<Output>(
    cancel: &Cancel,
    limit: Duration,
    mut transfer: impl FnMut() -> io::Result<Output>,
) -> io::Result<Output> {
    let start = Instant::now();
    loop {
        match transfer() {
            Err(error) if is_short_wait(&error) => {
                if cancel.is_cancelled() {
                    return Err(io::Error::new(ErrorKind::ConnectionAborted, "cancelled"));
                }
                if start.elapsed() >= limit {
                    return Err(io::Error::from(ErrorKind::TimedOut));
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => (),
            outcome => return outcome,
        }
    }
}

/// Whether a socket with a timeout gave up waiting, which is spelled either way
/// depending on the system.
fn is_short_wait(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock)
}

/// The addresses of a host. This blocks for as long as the resolver does.
pub(crate) fn resolve(address: &Address) -> RemoteResult<Vec<SocketAddr>> {
    let found = (address.host.as_str(), address.port)
        .to_socket_addrs()
        .map(Iterator::collect::<Vec<_>>)
        .unwrap_or_default();
    if found.is_empty() {
        return Err(RemoteError::HostNotFound {
            host: address.host.clone(),
        });
    }
    Ok(found)
}

pub(crate) fn connect_to_any(candidates: &[SocketAddr]) -> io::Result<TcpStream> {
    let mut failure = io::Error::from(ErrorKind::AddrNotAvailable);
    for candidate in candidates {
        match TcpStream::connect_timeout(candidate, CONNECT_LIMIT) {
            Ok(stream) => return Ok(stream),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

pub(crate) fn connection_error(address: &Address, source: io::Error) -> RemoteError {
    let address = address.to_string();
    match source.kind() {
        ErrorKind::ConnectionRefused => RemoteError::ConnectionRefused { address },
        ErrorKind::TimedOut => RemoteError::TimedOut { address },
        _ => RemoteError::Connection { address, source },
    }
}

#[cfg(test)]
mod tests;
