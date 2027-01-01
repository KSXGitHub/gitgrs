//! Speaking with a program on this machine.

use super::conversation::{Speaker, is_about_missing_repository};
use crate::{
    RemoteError, RemoteResult, RemoteUrl, interruptible::POLL_INTERVAL, socket::patiently,
};
use bstr::ByteSlice;
use command_extra::CommandExtra;
use gitgrs_worker::Cancel;
use std::{
    io::{self, ErrorKind, PipeReader, Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, ExitStatus},
    sync::mpsc::{Receiver, channel},
    thread,
    time::Duration,
};

/// How long to sleep between two looks at whether a program has ended.
const EXIT_POLL: Duration = Duration::from_millis(5);

/// How much of a complaint is kept.
const LONGEST_COMPLAINT: usize = 64 * 1024;

/// How long to wait for more of a complaint. A program that keeps a connection
/// open in the background holds its standard error open as well.
const LINGER: Duration = Duration::from_millis(200);

/// A program that passes on what a command on a server says.
pub(super) struct Process {
    name: String,
    url: RemoteUrl,
    input: UnixStream,
    output: UnixStream,
    complaints: Receiver<Vec<u8>>,
    /// Dropped last, because it waits for a program that goes on until the streams
    /// are closed.
    running: Running,
}

impl Process {
    pub(super) fn start(
        program: Command,
        name: String,
        url: &RemoteUrl,
        cancel: &Cancel,
    ) -> RemoteResult<Self> {
        let url = url.clone();
        Self::connect(program, name.clone(), url, cancel)
            .map_err(|error| cannot_start(&name, &error))
    }

    fn connect(
        program: Command,
        name: String,
        url: RemoteUrl,
        cancel: &Cancel,
    ) -> io::Result<Self> {
        // Waiting for a socket can have a time limit, and waiting for a pipe cannot.
        let (input, its_input) = UnixStream::pair()?;
        let (output, its_output) = UnixStream::pair()?;
        input.set_write_timeout(Some(POLL_INTERVAL))?;
        output.set_read_timeout(Some(POLL_INTERVAL))?;
        let (complaints, its_errors) = io::pipe()?;
        let program = program
            .with_stdin(OwnedFd::from(its_input).into())
            .with_stdout(OwnedFd::from(its_output).into())
            .with_stderr(its_errors.into());
        Ok(Self {
            running: Running::start(program, cancel)?,
            input,
            output,
            complaints: collect(complaints)?,
            name,
            url,
        })
    }

    /// Fail if the program did, which has nothing more to say.
    fn check_end(&mut self) -> RemoteResult<()> {
        // It fails when the program has closed the connection itself.
        let _ = self.input.shutdown(Shutdown::Write);
        if self.running.wait()?.success() {
            return Ok(());
        }
        let mut complaint = Vec::new();
        while let Ok(more) = self.complaints.recv_timeout(LINGER) {
            complaint.extend(more);
        }
        let complaint = complaint.to_str_lossy();
        let complaint = complaint.trim();
        if is_about_missing_repository(complaint) {
            return Err(RemoteError::RepositoryNotFound {
                url: self.url.to_string(),
            });
        }
        let name = &self.name;
        Err(RemoteError::Ssh {
            reason: match complaint {
                "" => format!("“{name}” has failed without a message"),
                complaint => format!("“{name}” has failed: {complaint}"),
            },
        })
    }
}

impl Speaker for Process {
    fn read(&mut self, buffer: &mut [u8]) -> RemoteResult<usize> {
        let mut output = &self.output;
        match patiently(&self.running.cancel, Duration::MAX, || output.read(buffer)) {
            Ok(0) | Err(_) => self.check_end().map(|()| 0),
            Ok(length) => Ok(length),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> RemoteResult<()> {
        let mut input = &self.input;
        let mut unsent = bytes;
        while !unsent.is_empty() {
            match patiently(&self.running.cancel, Duration::MAX, || input.write(unsent)) {
                Ok(length) => unsent = unsent.get(length..).unwrap_or_default(),
                Err(_) => {
                    self.check_end()?;
                    return Err(RemoteError::Ssh {
                        reason: format!("“{}” has closed the connection", self.name),
                    });
                }
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> RemoteResult<()> {
        Ok(())
    }
}

/// Keep what a program complains about. Something has to read it all, or else the
/// program waits.
fn collect(mut errors: PipeReader) -> io::Result<Receiver<Vec<u8>>> {
    let (sender, chunks) = channel();
    let mut space = LONGEST_COMPLAINT;
    let mut buffer = [0; 4096];
    let work = move || loop {
        let length = match errors.read(&mut buffer) {
            Ok(0) => return,
            Ok(length) => length,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        let chunk = buffer.iter().copied().take(length.min(space));
        // Nobody listens once the operation is over.
        let _ = sender.send(chunk.collect());
        space = space.saturating_sub(length);
    };
    thread::Builder::new()
        .name("gitgrs-remote-complaints".to_owned())
        .spawn(work)?;
    Ok(chunks)
}

pub(super) fn cannot_start(name: &str, error: &io::Error) -> RemoteError {
    RemoteError::Ssh {
        reason: format!("cannot start “{name}”: {error}"),
    }
}

/// A program that was started, which is over by the time that this is dropped. It
/// stays in the process group of this one, without which it could not ask the user
/// anything on a terminal.
pub(super) struct Running {
    child: Child,
    cancel: Cancel,
}

impl Running {
    pub(super) fn start(mut program: Command, cancel: &Cancel) -> io::Result<Self> {
        Ok(Self {
            child: program.spawn()?,
            cancel: cancel.clone(),
        })
    }

    /// Wait until the program ends.
    pub(super) fn wait(&mut self) -> RemoteResult<ExitStatus> {
        loop {
            if let Some(status) = self.child.try_wait().map_err(gix::Error::from_error)? {
                return Ok(status);
            }
            if self.cancel.is_cancelled() {
                return Err(RemoteError::Cancelled);
            }
            thread::sleep(EXIT_POLL);
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.wait().is_err() {
            // Both fail when there is no program any more.
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
