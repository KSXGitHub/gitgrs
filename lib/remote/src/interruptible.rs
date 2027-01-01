use crate::{RemoteError, RemoteResult};
use gitgrs_worker::Cancel;
use std::{
    sync::mpsc::{RecvTimeoutError, channel},
    thread,
    time::Duration,
};

/// How long a wait lasts before the cancellation is looked at again.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Wait for `work`, which cannot be cancelled itself, until it is done or the
/// operation is cancelled. A cancelled `work` goes on in the background, and what
/// it returns is dropped.
pub(crate) fn interruptible<Value: Send + 'static>(
    cancel: &Cancel,
    work: impl FnOnce() -> Value + Send + 'static,
) -> RemoteResult<Value> {
    let (sender, receiver) = channel();
    thread::Builder::new()
        .name("gitgrs-remote-wait".to_owned())
        .spawn(move || {
            // The receiver is gone when the operation was cancelled.
            let _ = sender.send(work());
        })
        .map_err(|source| RemoteError::Connection {
            address: "a helper thread".to_owned(),
            source,
        })?;
    loop {
        match receiver.recv_timeout(POLL_INTERVAL) {
            Ok(value) => return Ok(value),
            Err(RecvTimeoutError::Timeout) if cancel.is_cancelled() => {
                return Err(RemoteError::Cancelled);
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(RemoteError::Protocol {
                    reason: "a library failed without an error".to_owned(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
