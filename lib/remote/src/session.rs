use crate::{Credentials, Environment, RemoteError, RemoteResult};
use gitgrs_git::GitError;
use gitgrs_worker::{Cancel, Progress};
use gix_transport::packetline::read::Error as ErrorLine;
use std::{
    io::{self, ErrorKind},
    sync::{Arc, Mutex, PoisonError},
};

/// What an operation takes from whoever started it.
///
/// A clone shares the credentials, the cancellation and the progress with the
/// original.
#[derive(Clone, Debug)]
pub struct Session {
    pub credentials: Credentials,
    pub environment: Environment,
    pub cancel: Cancel,
    pub progress: Progress,
}

impl Session {
    /// A session with the environment of this process.
    #[must_use]
    pub fn new(credentials: Credentials) -> Self {
        Self {
            credentials,
            environment: Environment::current(),
            cancel: Cancel::default(),
            progress: Progress::default(),
        }
    }

    /// The session of an operation that begins now.
    pub(crate) fn for_operation(&self) -> Self {
        Self {
            credentials: self.credentials.for_operation(),
            ..self.clone()
        }
    }

    pub(crate) fn check_cancelled(&self) -> RemoteResult<()> {
        if self.cancel.is_cancelled() {
            return Err(RemoteError::Cancelled);
        }
        Ok(())
    }
}

/// Where a transport leaves the reason for a failure.
///
/// The protocol library passes on an [`io::Error`] alone, and wraps it several
/// times over, so the operation that used the transport asks here instead.
#[derive(Clone, Debug, Default)]
pub(crate) struct FailureSlot(Arc<Mutex<Option<RemoteError>>>);

impl FailureSlot {
    /// Keep `error` unless an earlier one is there, and return what the library
    /// gets to see.
    pub(crate) fn record(&self, error: RemoteError) -> io::Error {
        let description = error.to_string();
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(error);
        io::Error::other(description)
    }

    pub(crate) fn take(&self) -> Option<RemoteError> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// The reason why an operation of the library failed: the cancellation, what
    /// the transport recorded, or else what the library reported.
    pub(crate) fn explain(&self, session: &Session, reported: gix::Error) -> RemoteError {
        let reported = server_message(&reported).unwrap_or_else(|| reported.into());
        self.prefer(session, reported)
    }

    /// The cancellation or what the transport recorded, or else `error`.
    pub(crate) fn prefer(&self, session: &Session, error: RemoteError) -> RemoteError {
        if session.cancel.is_cancelled() {
            return RemoteError::Cancelled;
        }
        self.take().unwrap_or_else(|| {
            if is_hangup(&error) {
                RemoteError::ConnectionClosed
            } else {
                error
            }
        })
    }
}

/// Whether the library was in the middle of an answer when the connection ended.
fn is_hangup(error: &RemoteError) -> bool {
    let RemoteError::Repository(GitError::Library(error)) = error else {
        return false;
    };
    error
        .iter_errors()
        .filter_map(|error| error.downcast_ref::<io::Error>())
        .any(|error| error.kind() == ErrorKind::UnexpectedEof)
}

/// What the server said, if an error comes from a line that reports one.
fn server_message(error: &gix::Error) -> Option<RemoteError> {
    error
        .iter_errors()
        .find_map(|error| {
            let wrapped = error
                .downcast_ref::<io::Error>()
                .and_then(io::Error::get_ref)
                .and_then(|inner| inner.downcast_ref::<ErrorLine>());
            wrapped.or_else(|| error.downcast_ref::<ErrorLine>())
        })
        .map(|line| RemoteError::Server {
            message: line.message.to_string(),
        })
}
