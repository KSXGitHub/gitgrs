//! The other side of a D-Bus connection, which a test plays itself.

use super::{
    Body, Message, Signal,
    body::{align, length_of, write_array, write_signature, write_text, write_u32},
    message::{Extent, read_message},
};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg},
};
use std::{
    fs::File,
    io::{BufRead, BufReader, IoSliceMut, Write},
    mem::MaybeUninit,
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    time::Duration,
};
use tempfile::{TempDir, tempdir};

const PATH: u8 = 1;
const INTERFACE: u8 = 2;
const MEMBER: u8 = 3;
const REPLY_SERIAL: u8 = 5;
const SENDER: u8 = 7;
const SIGNATURE: u8 = 8;

const RETURN: u8 = 2;
const SIGNAL: u8 = 4;

/// The unique name of whoever answers the calls.
pub(crate) const ANSWERER: &str = ":1.7";

/// How long a test waits for a client before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct FakeBus {
    directory: TempDir,
    listener: UnixListener,
}

/// The bus as one client sees it.
pub(crate) struct Peer {
    stream: UnixStream,
    unread: Vec<u8>,
    /// Calls are numbered from one.
    serial: u32,
    files: Vec<File>,
}

impl FakeBus {
    pub(crate) fn start() -> Self {
        let directory = tempdir().unwrap();
        let listener = UnixListener::bind(socket(directory.path())).unwrap();
        Self {
            directory,
            listener,
        }
    }

    pub(crate) fn address(&self) -> String {
        format!("unix:path={}", socket(self.directory.path()).display())
    }

    fn wait_for_client(&self) -> UnixStream {
        let mut clients = [PollFd::new(&self.listener, PollFlags::IN)];
        let patience = Timespec::try_from(PATIENCE).unwrap();
        assert_eq!(poll(&mut clients, Some(&patience)), Ok(1), "no client came");
        let (stream, _) = self.listener.accept().unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        stream
    }

    /// Wait for a client, and say something else than that it is welcome.
    pub(crate) fn turn_away(&self, answer: &str) {
        let mut stream = self.wait_for_client();
        stream.write_all(answer.as_bytes()).unwrap();
        // The client would find an error in the place of the answer if this did not read.
        std::io::copy(&mut stream, &mut std::io::sink()).unwrap();
    }

    /// Wait for a client, and go through what every connection begins with.
    pub(crate) fn accept(&self) -> Peer {
        let mut stream = self.wait_for_client();
        let mut lines = BufReader::new(stream.try_clone().unwrap());
        let mut read_line = || {
            let mut line = String::new();
            lines.read_line(&mut line).unwrap();
            line
        };
        assert!(read_line().starts_with("\0AUTH EXTERNAL "));
        write!(stream, "OK 0123\r\n").unwrap();
        assert_eq!(read_line(), "NEGOTIATE_UNIX_FD\r\n");
        write!(stream, "AGREE_UNIX_FD\r\n").unwrap();
        assert_eq!(read_line(), "BEGIN\r\n");
        let unread = lines.buffer().to_vec();
        let mut peer = Peer {
            stream,
            unread,
            serial: 0,
            files: Vec::new(),
        };
        assert_eq!(peer.take_call().member, "Hello");
        peer.answer(&Body::new().text(":1.5"));
        peer
    }
}

fn socket(directory: &Path) -> std::path::PathBuf {
    directory.join("bus")
}

impl Peer {
    pub(crate) fn take_call(&mut self) -> Message {
        loop {
            let extent = Extent::of(&self.unread).unwrap();
            if let Some(extent) = extent.filter(|extent| extent.whole <= self.unread.len()) {
                let message: Vec<_> = self.unread.drain(..extent.whole).collect();
                self.serial = self.serial.saturating_add(1);
                return read_message(&message, extent).unwrap();
            }
            self.read_more();
        }
    }

    pub(crate) fn take_files(&mut self) -> Vec<File> {
        std::mem::take(&mut self.files)
    }

    fn read_more(&mut self) {
        let mut bytes = [0; 4096];
        let mut space = [MaybeUninit::uninit(); 256];
        let mut ancillary = RecvAncillaryBuffer::new(&mut space);
        let received = recvmsg(
            &self.stream,
            &mut [IoSliceMut::new(&mut bytes)],
            &mut ancillary,
            RecvFlags::empty(),
        )
        .unwrap();
        assert_ne!(received.bytes, 0, "the client left");
        self.unread.extend(&bytes[..received.bytes]);
        for message in ancillary.drain() {
            if let RecvAncillaryMessage::ScmRights(files) = message {
                self.files.extend(files.map(File::from));
            }
        }
    }

    /// Answer the last call.
    pub(crate) fn answer(&mut self, body: &Body) {
        let serial = self.serial;
        let message = encode(RETURN, body, |bytes| {
            begin_field(bytes, REPLY_SERIAL, "u");
            write_u32(bytes, serial);
            begin_field(bytes, SENDER, "s");
            write_text(bytes, ANSWERER);
        });
        self.stream.write_all(&message).unwrap();
    }

    pub(crate) fn signal(&mut self, signal: Signal<'_>, body: &Body) {
        let message = encode(SIGNAL, body, |bytes| {
            let texts = [
                (PATH, "o", signal.path),
                (INTERFACE, "s", signal.interface),
                (MEMBER, "s", signal.member),
                (SENDER, "s", signal.sender),
            ];
            for (code, kind, text) in texts {
                begin_field(bytes, code, kind);
                write_text(bytes, text);
            }
        });
        self.stream.write_all(&message).unwrap();
    }

    /// Wait until the client has closed the connection.
    pub(crate) fn wait_for_end(mut self) {
        std::io::copy(&mut self.stream, &mut std::io::sink()).unwrap();
    }
}

fn encode(kind: u8, body: &Body, write_fields: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut bytes = vec![b'l', kind, 0, 1];
    write_u32(&mut bytes, length_of(body.bytes().len()));
    write_u32(&mut bytes, 1);
    write_array(&mut bytes, 8, |bytes| {
        write_fields(bytes);
        begin_field(bytes, SIGNATURE, "g");
        write_signature(bytes, body.signature());
    });
    align(&mut bytes, 8);
    bytes.extend(body.bytes());
    bytes
}

fn begin_field(bytes: &mut Vec<u8>, code: u8, kind: &str) {
    align(bytes, 8);
    bytes.push(code);
    write_signature(bytes, kind);
}
