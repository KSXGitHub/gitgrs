//! Texts on their way through a pipe, in either direction.

use crate::clipboard::{MOST_BYTES, Paste, Pasted, TextTarget};
use rustix::{
    event::PollFlags,
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
};
use std::{
    fs::File,
    io::{self, ErrorKind, PipeReader, Read, Write},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::Arc,
    time::Instant,
};

#[cfg(test)]
mod tests;

/// How much of a text is moved before the window does something else.
const BYTES_PER_TURN: usize = 1024 * 1024;

/// What the other side of a pipe allows at once.
const BYTES_PER_CALL: usize = 64 * 1024;

/// How far a transfer is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stage {
    Moving,
    Complete,
    Failed,
}

/// Have calls return instead of waiting for the other program.
fn never_wait(descriptor: impl AsFd) -> io::Result<()> {
    let flags = fcntl_getfl(&descriptor)?;
    fcntl_setfl(&descriptor, flags | OFlags::NONBLOCK)?;
    Ok(())
}

/// A text on its way from another program.
pub(super) struct Incoming {
    pipe: PipeReader,
    target: TextTarget,
    paste: Paste,
    bytes: Vec<u8>,
    stage: Stage,
    moved: Instant,
}

impl Incoming {
    pub(super) fn new(pipe: PipeReader, target: TextTarget, paste: Paste) -> io::Result<Self> {
        never_wait(&pipe)?;
        Ok(Self {
            pipe,
            target,
            paste,
            bytes: Vec::new(),
            stage: Stage::Moving,
            moved: Instant::now(),
        })
    }

    pub(super) fn moved(&self) -> Instant {
        self.moved
    }

    pub(super) fn is_done(&self) -> bool {
        self.stage != Stage::Moving
    }

    /// Take what is there. Returns the text when it is complete.
    pub(super) fn advance(&mut self) -> Option<Pasted> {
        let before = self.bytes.len();
        let limit = before.saturating_add(BYTES_PER_TURN);
        let mut part = vec![0; BYTES_PER_CALL];
        while self.stage == Stage::Moving && self.bytes.len() < limit {
            match self.pipe.read(&mut part) {
                Ok(0) => self.stage = Stage::Complete,
                Ok(count) => self.bytes.extend(part.iter().take(count)),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => self.stage = Stage::Failed,
            }
            if self.bytes.len() > MOST_BYTES {
                self.stage = Stage::Failed;
            }
        }
        if self.bytes.len() > before {
            self.moved = Instant::now();
        }
        (self.stage == Stage::Complete).then(|| Pasted {
            paste: self.paste,
            text: self.target.decode(&self.bytes),
        })
    }

    pub(super) fn source(&self) -> (BorrowedFd<'_>, PollFlags) {
        (self.pipe.as_fd(), PollFlags::IN)
    }
}

/// A text on its way to another program.
pub(super) struct Outgoing {
    pipe: File,
    bytes: Arc<[u8]>,
    /// How many bytes have been written.
    sent: usize,
    stage: Stage,
    moved: Instant,
}

impl Outgoing {
    pub(super) fn new(pipe: OwnedFd, bytes: Arc<[u8]>) -> io::Result<Self> {
        never_wait(&pipe)?;
        Ok(Self {
            pipe: pipe.into(),
            bytes,
            sent: 0,
            stage: Stage::Moving,
            moved: Instant::now(),
        })
    }

    pub(super) fn moved(&self) -> Instant {
        self.moved
    }

    pub(super) fn is_done(&self) -> bool {
        self.stage != Stage::Moving
    }

    /// Write as much as the other program takes now.
    pub(super) fn advance(&mut self) {
        let before = self.sent;
        let limit = before.saturating_add(BYTES_PER_TURN);
        while self.stage == Stage::Moving && self.sent < limit {
            let rest = self.bytes.get(self.sent..).unwrap_or_default();
            if rest.is_empty() {
                self.stage = Stage::Complete;
                break;
            }
            match self.pipe.write(rest) {
                Ok(0) => self.stage = Stage::Failed,
                Ok(count) => self.sent = self.sent.saturating_add(count),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => self.stage = Stage::Failed,
            }
        }
        if self.sent > before {
            self.moved = Instant::now();
        }
    }

    pub(super) fn source(&self) -> (BorrowedFd<'_>, PollFlags) {
        (self.pipe.as_fd(), PollFlags::OUT)
    }
}
