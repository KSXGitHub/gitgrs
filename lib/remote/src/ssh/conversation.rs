//! What the protocol library reads from and writes to.

use crate::{RemoteResult, session::FailureSlot};
use std::{
    io::{self, Read, Write},
    sync::{Arc, Mutex, PoisonError},
};

/// A program that speaks the protocol of git.
pub(super) trait Speaker {
    /// Wait for output and take it. There is none once the program has ended well.
    fn read(&mut self, buffer: &mut [u8]) -> RemoteResult<usize>;

    fn write(&mut self, bytes: &[u8]) -> RemoteResult<()>;

    /// Send what was written.
    fn flush(&mut self) -> RemoteResult<()>;
}

/// One half of the connection to a program. The protocol library takes the
/// halves apart.
#[derive(Clone)]
pub(super) struct Half {
    program: Arc<Mutex<dyn Speaker + Send>>,
    failures: FailureSlot,
}

impl Half {
    pub(super) fn new(program: impl Speaker + Send + 'static, failures: &FailureSlot) -> Self {
        Self {
            program: Arc::new(Mutex::new(program)),
            failures: failures.clone(),
        }
    }

    fn with<Output>(
        &self,
        access: impl FnOnce(&mut (dyn Speaker + Send + 'static)) -> RemoteResult<Output>,
    ) -> io::Result<Output> {
        let mut program = self.program.lock().unwrap_or_else(PoisonError::into_inner);
        access(&mut *program).map_err(|error| self.failures.record(error))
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
        self.with(Speaker::flush)
    }
}

/// Whether a server says on the standard error of a program that it has no such
/// repository.
pub(super) fn is_about_missing_repository(complaint: &str) -> bool {
    let complaint = complaint.to_lowercase();
    [
        "does not appear to be a git repository",
        "repository not found",
        "could not be found",
    ]
    .iter()
    .any(|phrase| complaint.contains(phrase))
}
