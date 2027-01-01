use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

static COUNT: Mutex<usize> = Mutex::new(0);
static ENDED: Condvar = Condvar::new();

/// Kept as long as a program is running.
pub(crate) struct Running(());

impl Running {
    pub(crate) fn begin() -> Self {
        let mut count = count();
        *count = count.saturating_add(1);
        Self(())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut count = count();
        *count = count.saturating_sub(1);
        ENDED.notify_all();
    }
}

fn count() -> MutexGuard<'static, usize> {
    COUNT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a program that [`run`](crate::run) has started is still running.
#[must_use]
pub fn are_programs_running() -> bool {
    *count() > 0
}

/// Wait until every program that [`run`](crate::run) has started has ended.
///
/// This process reads what they print. If it ended before them, the next thing that one of
/// them prints would end that program, whatever the user has not saved in it.
pub fn wait_for_programs() {
    let count = ENDED.wait_while(count(), |count| *count > 0);
    drop(count);
}
