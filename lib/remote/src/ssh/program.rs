use super::{
    host_key::library_error,
    login::Connection,
    runner::{Either, Runner, either},
};
use crate::{
    RemoteError, RemoteResult, RemoteUrl,
    session::FailureSlot,
    socket::{Address, SILENCE_LIMIT},
};
use bstr::ByteSlice;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, client::Msg};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    pin::pin,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

/// How much is collected before it is sent.
const PACKET_SIZE: usize = 32 * 1024;

/// How much of what a program reports is kept.
const LONGEST_COMPLAINT: usize = 64 * 1024;

/// How long a program may take to end after its output has ended.
const EXIT_LIMIT: Duration = Duration::from_secs(5);

/// A program that runs on the server.
pub(super) struct Program {
    runner: Runner,
    /// The connections to each server on the way, which close when they are
    /// dropped.
    _connections: Vec<Connection>,
    address: Address,
    url: RemoteUrl,
    output: ChannelReadHalf,
    input: ChannelWriteHalf<Msg>,
    unsent: Vec<u8>,
    received: Received,
    failures: FailureSlot,
}

/// What the program sent.
#[derive(Default)]
struct Received {
    /// The output that nobody has read.
    unread: VecDeque<u8>,
    /// What the program wrote to its standard error.
    complaint: Vec<u8>,
    exit_status: Option<u32>,
    /// Whether the server has refused to start the program.
    is_refused: bool,
    has_started: bool,
    output_ended: bool,
    is_over: bool,
}

impl Received {
    fn take(&mut self, message: Option<ChannelMsg>) {
        match message {
            Some(ChannelMsg::Data { data }) => self.unread.extend(data.iter()),
            Some(ChannelMsg::ExtendedData { data, .. }) => {
                let space = LONGEST_COMPLAINT.saturating_sub(self.complaint.len());
                self.complaint.extend(data.iter().take(space));
            }
            Some(ChannelMsg::ExitStatus { exit_status }) => self.exit_status = Some(exit_status),
            Some(ChannelMsg::Success) => self.has_started = true,
            Some(ChannelMsg::Failure) => self.is_refused = true,
            Some(ChannelMsg::Eof) => self.output_ended = true,
            Some(ChannelMsg::Close) | None => {
                self.output_ended = true;
                self.is_over = true;
            }
            Some(_) => (),
        }
    }
}

/// Where a program runs, and what for.
pub(super) struct Place {
    pub address: Address,
    pub url: RemoteUrl,
    pub failures: FailureSlot,
}

impl Program {
    /// Run `command` on the server at the end of `connections`.
    pub(super) fn start(
        runner: Runner,
        connections: Vec<Connection>,
        place: Place,
        command: &[u8],
        variables: &[(&str, &str)],
    ) -> RemoteResult<Self> {
        let Place {
            address,
            url,
            failures,
        } = place;
        let Some(connection) = connections.last() else {
            return Err(RemoteError::Ssh {
                reason: "there is no connection".to_owned(),
            });
        };
        let channel = runner
            .wait(&address.to_string(), SILENCE_LIMIT, async {
                let channel = connection.channel_open_session().await?;
                for (name, value) in variables {
                    channel.set_env(false, *name, *value).await?;
                }
                channel.exec(true, command).await?;
                Ok(channel)
            })?
            .map_err(|error| library_error(&address, error))?;
        let (output, input) = channel.split();
        let mut program = Self {
            runner,
            _connections: connections,
            address,
            url,
            output,
            input,
            unsent: Vec::new(),
            received: Received::default(),
            failures,
        };
        while !program.received.has_started && !program.received.is_over {
            program.receive(SILENCE_LIMIT)?;
            if program.received.is_refused {
                return Err(RemoteError::Ssh {
                    reason: format!("{} does not run git commands", program.address),
                });
            }
        }
        Ok(program)
    }

    fn receive(&mut self, limit: Duration) -> RemoteResult<()> {
        let message = self
            .runner
            .wait(&self.address.to_string(), limit, self.output.wait())?;
        self.received.take(message);
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8]) -> RemoteResult<usize> {
        self.send()?;
        while self.received.unread.is_empty() && !self.received.output_ended {
            self.receive(SILENCE_LIMIT)?;
        }
        if self.received.unread.is_empty() {
            self.check_exit()?;
        }
        // This source never fails.
        Ok(self.received.unread.read(buffer).unwrap_or_default())
    }

    /// Fail if the program did, which the other side reports after the output.
    fn check_exit(&mut self) -> RemoteResult<()> {
        while !self.received.is_over {
            match self.receive(EXIT_LIMIT) {
                Err(RemoteError::TimedOut { .. }) => break,
                received => received?,
            }
        }
        let complaint = self.received.complaint.to_str_lossy();
        let complaint = complaint.trim();
        match self.received.exit_status {
            Some(0) => Ok(()),
            None if complaint.is_empty() => Err(RemoteError::Ssh {
                reason: format!("{} closed the connection", self.address),
            }),
            _ => Err(explain_complaint(&self.url, complaint)),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> RemoteResult<()> {
        self.unsent.extend_from_slice(bytes);
        if self.unsent.len() < PACKET_SIZE {
            return Ok(());
        }
        self.send()
    }

    /// Send what was written. What the program writes in the meantime is taken
    /// in, because a program that cannot write may stop reading.
    fn send(&mut self) -> RemoteResult<()> {
        if self.unsent.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.unsent);
        let sending = self.input.data_bytes(bytes);
        let mut sending = pin!(sending);
        let address = self.address.to_string();
        loop {
            let next = either(sending.as_mut(), self.output.wait());
            match self.runner.wait(&address, SILENCE_LIMIT, next)? {
                Either::First(sent) => {
                    return sent.map_err(|error| library_error(&self.address, error));
                }
                Either::Second(message) => self.received.take(message),
            }
            if self.received.is_over {
                return Err(explain_complaint(
                    &self.url,
                    self.received.complaint.to_str_lossy().trim(),
                ));
            }
        }
    }
}

/// What a server means by a message on the standard error of a program.
fn explain_complaint(url: &RemoteUrl, complaint: &str) -> RemoteError {
    const MISSING: [&str; 3] = [
        "does not appear to be a git repository",
        "repository not found",
        "could not be found",
    ];
    let lower_case = complaint.to_lowercase();
    if MISSING.iter().any(|phrase| lower_case.contains(phrase)) {
        return RemoteError::RepositoryNotFound {
            url: url.to_string(),
        };
    }
    RemoteError::Server {
        message: if complaint.is_empty() {
            "the program has failed without a message".to_owned()
        } else {
            complaint.to_owned()
        },
    }
}

/// One half of the connection to a program. The protocol library takes the
/// halves apart.
#[derive(Clone)]
pub(super) struct Half(Arc<Mutex<Program>>);

impl Half {
    pub(super) fn new(program: Program) -> Self {
        Self(Arc::new(Mutex::new(program)))
    }

    fn with<Output>(
        &self,
        access: impl FnOnce(&mut Program) -> RemoteResult<Output>,
    ) -> io::Result<Output> {
        let mut program = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        access(&mut program).map_err(|error| program.failures.record(error))
    }
}

impl Read for Half {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.with(|program| program.read(buffer))
    }
}

impl Write for Half {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.with(|program| program.write(bytes))
            .map(|()| bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.with(Program::send)
    }
}
