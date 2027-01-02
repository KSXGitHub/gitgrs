//! Running a program that the user configured, without waiting for it longer than
//! the user wants to.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use running::{are_programs_printing, wait_for_programs};

use gitgrs_worker::Cancel;
use running::Printing;
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process_group, test_kill_process_group, waitid,
};
use std::{
    io::{self, PipeReader, Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

mod running;

const POLL: Duration = Duration::from_millis(10);
/// How long a program may take to end when it is asked to.
const PATIENCE: Duration = Duration::from_secs(1);
/// How long to wait for more output after a program ended. Something that it left
/// running in the background can hold the pipe open for ever.
const LINGER: Duration = Duration::from_millis(200);
/// More output than this is read and dropped.
const OUTPUT_LIMIT: usize = 1 << 20;
const CHUNK_BYTES: usize = 8 << 10;

/// The variables that name a repository. This program may have inherited some that name
/// another one than the program it starts is to work on.
const REPOSITORY_VARIABLES: [&str; 8] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_NAMESPACE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_WORK_TREE",
];

/// The variables that let one window come to the front. The one of this program has used them
/// up.
const FOCUS_VARIABLES: [&str; 2] = ["DESKTOP_STARTUP_ID", "XDG_ACTIVATION_TOKEN"];

/// Let a program find the repository that its working directory is in.
pub fn forget_repository(command: &mut Command) {
    for variable in REPOSITORY_VARIABLES {
        command.env_remove(variable);
    }
}

/// How a program ended.
#[derive(Debug)]
pub enum Ending {
    Cancelled,
    /// It was ended, because it asked for something on the terminal that this program was
    /// started from. Only a program in the foreground can do that, and every other one is
    /// stopped until somebody brings it there.
    AskedOnTerminal,
    Exited {
        status: ExitStatus,
        /// Both streams, in the order in which the program wrote to them.
        output: String,
    },
}

/// Run a program in a process group of its own, which ends with it when the user
/// cancels.
///
/// # Errors
///
/// If the program cannot be started or waited for.
pub fn run(command: &mut Command, input: Vec<u8>, cancel: &Cancel) -> io::Result<Ending> {
    for variable in FOCUS_VARIABLES {
        command.env_remove(variable);
    }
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

/// Read until nobody can write any more. What the program left running may print long after
/// its end, and the next thing that it prints without a reader would end it.
fn read_in_background(mut reader: PipeReader) -> io::Result<Receiver<Vec<u8>>> {
    let (sender, chunks) = mpsc::channel();
    let printing = Printing::begin();
    in_background(move || {
        let _printing = printing;
        let mut buffer = [0; CHUNK_BYTES];
        loop {
            let chunk = match reader.read(&mut buffer) {
                Ok(0) => return,
                Ok(length) => buffer.iter().copied().take(length).collect(),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            };
            // Nobody may want to know it any more.
            let _ = sender.send(chunk);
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
            if ended.is_none() && self.waits_for_terminal() {
                return Ok(Ending::AskedOnTerminal);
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
                    status,
                    output: String::from_utf8_lossy(&output).into_owned(),
                });
            }
        }
    }

    fn waits_for_terminal(&self) -> bool {
        let leader = WaitId::Pid(Pid::from_child(&self.leader));
        let options = WaitIdOptions::STOPPED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        let Ok(Some(status)) = waitid(leader, options) else {
            return false;
        };
        let signals = [Signal::TTIN, Signal::TTOU].map(Signal::as_raw);
        let signal = status.stopping_signal();
        signal.is_some_and(|signal| signals.contains(&signal))
    }

    /// Whether a program of the group is there. One of them can outlive the leader.
    fn has_members(&mut self) -> bool {
        // A leader that has ended is a member of it until it is waited for.
        matches!(self.leader.try_wait(), Ok(None))
            || test_kill_process_group(Pid::from_child(&self.leader)).is_ok()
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
        // One that is stopped does not hear the first.
        self.signal(Signal::CONT);
        let asked = Instant::now();
        while asked.elapsed() < PATIENCE {
            if !self.has_members() {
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
