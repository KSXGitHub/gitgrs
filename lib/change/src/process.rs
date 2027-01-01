//! Running a program that the user configured, without waiting for it longer than
//! the user wants to.

use gitgrs_worker::Cancel;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    io::{self, PipeReader, Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(10);
/// How long a program may take to end when it is asked to.
const PATIENCE: Duration = Duration::from_secs(1);
/// How long to wait for more output after a program ended. Something that it left
/// running in the background can hold the pipe open for ever.
const LINGER: Duration = Duration::from_millis(200);
/// More output than this is read and dropped.
const OUTPUT_LIMIT: usize = 1 << 20;
const CHUNK_BYTES: usize = 8 << 10;

#[derive(Debug)]
pub(crate) enum Ending {
    Cancelled,
    Exited {
        is_success: bool,
        /// Both streams, in the order in which the program wrote to them.
        output: String,
    },
}

/// Run a program in a process group of its own, which ends with it when the user
/// cancels.
pub(crate) fn run(command: &mut Command, input: Vec<u8>, cancel: &Cancel) -> io::Result<Ending> {
    let (reader, writer) = io::pipe()?;
    let chunks = read_in_background(reader)?;
    let child = command
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .spawn();
    // The command would hold the pipe open from this side.
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let mut group = Group {
        leader: child?,
        is_running: true,
    };
    if let Some(mut stdin) = group.leader.stdin.take() {
        // A program that does not read its input is free to.
        in_background(move || drop(stdin.write_all(&input)))?;
    }
    group.watch(&chunks, cancel)
}

fn in_background(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name("gitgrs-pipe".to_owned())
        .spawn(work)
        .map(drop)
}

fn read_in_background(mut reader: PipeReader) -> io::Result<Receiver<Vec<u8>>> {
    let (sender, chunks) = mpsc::channel();
    in_background(move || {
        let mut buffer = [0; CHUNK_BYTES];
        loop {
            let chunk = match reader.read(&mut buffer) {
                Ok(0) => return,
                Ok(length) => buffer.iter().copied().take(length).collect(),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            };
            if sender.send(chunk).is_err() {
                return;
            }
        }
    })?;
    Ok(chunks)
}

/// Wait a moment for more output, and say whether there can be any after it.
fn receive(chunks: &Receiver<Vec<u8>>, output: &mut Vec<u8>) -> bool {
    match chunks.recv_timeout(POLL) {
        Ok(chunk) if output.len() < OUTPUT_LIMIT => output.extend(chunk),
        Ok(_) | Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => return false,
    }
    true
}

struct Group {
    leader: Child,
    is_running: bool,
}

impl Group {
    fn watch(&mut self, chunks: &Receiver<Vec<u8>>, cancel: &Cancel) -> io::Result<Ending> {
        let mut output = Vec::new();
        let mut ended: Option<(ExitStatus, Instant)> = None;
        let mut is_pipe_open = true;
        loop {
            if cancel.is_cancelled() {
                return Ok(Ending::Cancelled);
            }
            if is_pipe_open {
                is_pipe_open = receive(chunks, &mut output);
            } else {
                thread::sleep(POLL);
            }
            if ended.is_none() {
                ended = self
                    .leader
                    .try_wait()?
                    .map(|status| (status, Instant::now()));
                self.is_running = ended.is_none();
            }
            if let Some((status, since)) = ended
                && !(is_pipe_open && since.elapsed() < LINGER)
            {
                return Ok(Ending::Exited {
                    is_success: status.success(),
                    output: String::from_utf8_lossy(&output).into_owned(),
                });
            }
        }
    }

    fn signal(&self, signal: Signal) {
        // It fails when the group has just ended.
        let _ = kill_process_group(Pid::from_child(&self.leader), signal);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if !self.is_running {
            return;
        }
        self.signal(Signal::TERM);
        let asked = Instant::now();
        while asked.elapsed() < PATIENCE {
            if !matches!(self.leader.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(POLL);
        }
        self.signal(Signal::KILL);
        let _ = self.leader.wait();
    }
}

#[cfg(test)]
mod tests;
