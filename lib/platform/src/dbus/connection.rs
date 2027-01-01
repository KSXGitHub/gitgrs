use super::{
    Body, Value,
    address::connect,
    message::{Call, Extent, Kind, Message, Signal, read_message},
};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
    net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg},
    process::getuid,
};
use std::{
    collections::VecDeque,
    io::{self, IoSlice, PipeReader, Read},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    time::Instant,
};

#[cfg(test)]
mod tests;

/// How much is read at a time.
const READ_BYTES: usize = 4096;

/// A longer message is not for this program, which asks for nothing that takes so much.
const LONGEST_MESSAGE: usize = 1024 * 1024;

/// The longest line that a bus answers during authentication.
const LONGEST_LINE: usize = 4096;

const BUS: Call = Call {
    destination: "org.freedesktop.DBus",
    path: "/org/freedesktop/DBus",
    interface: "org.freedesktop.DBus",
    member: "",
};

/// Says that another connection has a name now: the name, the old owner and the new one,
/// which is empty if there is none.
pub(crate) const NAME_OWNER_CHANGED: Signal = Signal {
    sender: BUS.destination,
    path: BUS.path,
    interface: BUS.interface,
    member: "NameOwnerChanged",
};

/// What ends a wait besides a message.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wait<'stop> {
    pub(crate) deadline: Option<Instant>,
    /// A pipe whose other end closes when nobody is interested any more.
    pub(crate) stop: Option<&'stop PipeReader>,
}

pub(crate) struct Connection {
    stream: UnixStream,
    /// What has arrived and is not a whole message yet.
    unread: Vec<u8>,
    /// How many of the next bytes belong to a message that is too long to keep.
    unwanted: usize,
    signals: VecDeque<Message>,
    last_serial: u32,
    /// The name that the bus gave to this connection, such as `:1.42`.
    name: String,
}

impl Connection {
    pub(crate) fn open(addresses: &str, wait: Wait<'_>) -> io::Result<Self> {
        let mut connection = Self {
            stream: connect(addresses)?,
            unread: Vec::new(),
            unwanted: 0,
            signals: VecDeque::new(),
            last_serial: 0,
            name: String::new(),
        };
        connection.authenticate(wait)?;
        let hello = Call {
            member: "Hello",
            ..BUS
        };
        let reply = connection.call(hello, &Body::new(), &[], wait)?;
        let name = reply.values.first().and_then(Value::as_text);
        connection.name = name.ok_or_else(protocol_error)?.to_owned();
        Ok(connection)
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Say who the user is, which the bus checks against the socket, and that files
    /// may be passed.
    fn authenticate(&mut self, wait: Wait<'_>) -> io::Result<()> {
        let user: String = getuid()
            .as_raw()
            .to_string()
            .bytes()
            .map(|digit| format!("{digit:02x}"))
            .collect();
        self.send(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes(), &[], wait)?;
        if !self.read_line(wait)?.starts_with("OK ") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.send(b"NEGOTIATE_UNIX_FD\r\n", &[], wait)?;
        // A bus that refuses says so again when a file is sent.
        self.read_line(wait)?;
        self.send(b"BEGIN\r\n", &[], wait)
    }

    fn read_line(&mut self, wait: Wait<'_>) -> io::Result<String> {
        loop {
            let end = self.unread.array_windows().position(|pair| pair == b"\r\n");
            if let Some(end) = end {
                let line: Vec<_> = self.unread.drain(..end.saturating_add(2)).collect();
                return Ok(String::from_utf8_lossy(&line).trim_end().to_owned());
            }
            if self.unread.len() > LONGEST_LINE {
                return Err(protocol_error());
            }
            self.read_more(wait)?;
        }
    }

    /// Ask for the signals that a rule matches.
    pub(crate) fn subscribe(&mut self, rule: &str, wait: Wait<'_>) -> io::Result<()> {
        let add_match = Call {
            member: "AddMatch",
            ..BUS
        };
        self.call(add_match, &Body::new().text(rule), &[], wait)?;
        Ok(())
    }

    /// Call a method and wait for its answer, which may be an error of the other side.
    pub(crate) fn call(
        &mut self,
        call: Call<'_>,
        body: &Body,
        files: &[BorrowedFd<'_>],
        wait: Wait<'_>,
    ) -> io::Result<Message> {
        self.last_serial = self.last_serial.wrapping_add(1).max(1);
        let serial = self.last_serial;
        let file_count = u32::try_from(files.len()).map_err(io::Error::other)?;
        let message = call.encode(serial, body, file_count);
        self.send(&message, files, wait)?;
        loop {
            let message = self.receive(wait)?;
            match message.kind {
                Kind::Return | Kind::Error if message.reply_serial == Some(serial) => {
                    return Ok(message);
                }
                Kind::Signal => self.signals.push_back(message),
                _ => {}
            }
        }
    }

    pub(crate) fn next_signal(&mut self, wait: Wait<'_>) -> io::Result<Message> {
        if let Some(signal) = self.signals.pop_front() {
            return Ok(signal);
        }
        loop {
            let message = self.receive(wait)?;
            if message.kind == Kind::Signal {
                return Ok(message);
            }
        }
    }

    /// The files travel with the first byte.
    fn send(
        &self,
        mut message: &[u8],
        mut files: &[BorrowedFd<'_>],
        wait: Wait<'_>,
    ) -> io::Result<()> {
        while !message.is_empty() {
            wait.until(&self.stream, PollFlags::OUT)?;
            let passed = SendAncillaryMessage::ScmRights(files);
            let mut space = vec![MaybeUninit::uninit(); passed.size()];
            let mut ancillary = SendAncillaryBuffer::new(&mut space);
            if !files.is_empty() && !ancillary.push(passed) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let slices = [IoSlice::new(message)];
            let flags = SendFlags::NOSIGNAL | SendFlags::DONTWAIT;
            match sendmsg(&self.stream, &slices, &mut ancillary, flags) {
                Ok(sent) => {
                    message = message.get(sent..).unwrap_or_default();
                    files = &[];
                }
                Err(Errno::AGAIN | Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Wait for a message that can be read, and skip the others. They are not for this
    /// program, which any other may send a message to.
    fn receive(&mut self, wait: Wait<'_>) -> io::Result<Message> {
        loop {
            let unwanted = self.unwanted.min(self.unread.len());
            self.unread.drain(..unwanted);
            self.unwanted = self.unwanted.saturating_sub(unwanted);
            match Extent::of(&self.unread).map_err(|_| protocol_error())? {
                Some(extent) if extent.whole > LONGEST_MESSAGE => self.unwanted = extent.whole,
                Some(extent) if extent.whole <= self.unread.len() => {
                    let bytes: Vec<_> = self.unread.drain(..extent.whole).collect();
                    if let Some(message) = read_message(&bytes, extent) {
                        return Ok(message);
                    }
                }
                _ => self.read_more(wait)?,
            }
        }
    }

    fn read_more(&mut self, wait: Wait<'_>) -> io::Result<()> {
        wait.until(&self.stream, PollFlags::IN)?;
        let mut bytes = [0; READ_BYTES];
        let count = self.stream.read(&mut bytes)?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.unread.extend(bytes.iter().take(count));
        Ok(())
    }
}

impl Wait<'_> {
    /// Wait until the other side has sent something, or has room for more.
    fn until(self, stream: &UnixStream, readiness: PollFlags) -> io::Result<()> {
        loop {
            let left = self
                .deadline
                .map(|deadline| deadline.saturating_duration_since(Instant::now()));
            let timeout = left.map(Timespec::try_from).and_then(Result::ok);
            let stream = PollFd::new(stream, readiness);
            let stop = self
                .stop
                .map(|stop| PollFd::from_borrowed_fd(stop.as_fd(), PollFlags::IN));
            let mut sources: Vec<_> = [Some(stream), stop].into_iter().flatten().collect();
            match poll(&mut sources, timeout.as_ref()) {
                Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
            }
            let is_stopped = sources
                .get(1)
                .is_some_and(|stop| !stop.revents().is_empty());
            return match is_stopped {
                true => Err(io::ErrorKind::Interrupted.into()),
                false => Ok(()),
            };
        }
    }
}

fn protocol_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the message bus sent something unexpected",
    )
}
