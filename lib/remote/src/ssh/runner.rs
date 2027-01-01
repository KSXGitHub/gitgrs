use crate::{RemoteError, RemoteResult, interruptible::POLL_INTERVAL};
use gitgrs_worker::Cancel;
use std::{
    future::Future,
    pin::{Pin, pin},
    task::Poll,
    time::Duration,
};
use tokio::{
    runtime::{Builder, EnterGuard, Runtime},
    time::timeout,
};

/// Runs the tasks of one connection, and only while the operation waits for it.
pub(super) struct Runner {
    runtime: Runtime,
    cancel: Cancel,
}

impl Runner {
    pub(super) fn new(cancel: &Cancel) -> RemoteResult<Self> {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|source| RemoteError::Connection {
                address: "the system".to_owned(),
                source,
            })?;
        Ok(Self {
            runtime,
            cancel: cancel.clone(),
        })
    }

    /// Let a socket be registered with the runtime while the guard exists.
    pub(super) fn enter(&self) -> EnterGuard<'_> {
        self.runtime.enter()
    }

    /// Wait for `work` until the operation is cancelled or the server has been
    /// silent for as long as `limit`.
    ///
    /// The time that a user takes to answer a prompt inside of `work` does not
    /// count.
    pub(super) fn wait<Output>(
        &self,
        address: &str,
        limit: Duration,
        work: impl Future<Output = Output>,
    ) -> RemoteResult<Output> {
        self.runtime.block_on(async {
            let mut work = pin!(work);
            let mut waited = Duration::ZERO;
            while waited < limit {
                if self.cancel.is_cancelled() {
                    return Err(RemoteError::Cancelled);
                }
                if let Ok(output) = timeout(POLL_INTERVAL, work.as_mut()).await {
                    return Ok(output);
                }
                waited = waited.saturating_add(POLL_INTERVAL);
            }
            Err(RemoteError::TimedOut {
                address: address.to_owned(),
            })
        })
    }
}

/// What ended first.
pub(super) enum Either<First, Second> {
    First(First),
    Second(Second),
}

/// Wait for one of two futures, looking at `first` before `second`.
pub(super) async fn either<First: Future, Second: Future>(
    mut first: Pin<&mut First>,
    second: Second,
) -> Either<First::Output, Second::Output> {
    let mut second = pin!(second);
    std::future::poll_fn(|context| {
        if let Poll::Ready(output) = first.as_mut().poll(context) {
            return Poll::Ready(Either::First(output));
        }
        second.as_mut().poll(context).map(Either::Second)
    })
    .await
}
