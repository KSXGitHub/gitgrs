//! The other side of a D-Bus connection, which a test plays itself.

use super::{
    Body, Message,
    body::{align, length_of, write_array, write_signature, write_text, write_u32},
    message::take_message,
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
const SIGNATURE: u8 = 8;

const RETURN: u8 = 2;
const SIGNAL: u8 = 4;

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

    /// Wait for a client, and go through what every connection begins with.
    pub(crate) fn accept(&self) -> Peer {
        let mut clients = [PollFd::new(&self.listener, PollFlags::IN)];
        let patience = Timespec::try_from(PATIENCE).unwrap();
        assert_eq!(poll(&mut clients, Some(&patience)), Ok(1), "no client came");
        let (mut stream, _) = self.listener.accept().unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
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
            if let Some((message, rest)) = take_message(&self.unread).unwrap() {
                self.unread = rest.to_vec();
                self.serial = self.serial.saturating_add(1);
                return message;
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
        });
        self.stream.write_all(&message).unwrap();
    }

    pub(crate) fn signal(&mut self, path: &str, interface: &str, member: &str, body: &Body) {
        let message = encode(SIGNAL, body, |bytes| {
            let texts = [
                (PATH, "o", path),
                (INTERFACE, "s", interface),
                (MEMBER, "s", member),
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
