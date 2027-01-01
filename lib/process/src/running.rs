use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

static COUNT: Mutex<usize> = Mutex::new(0);
static ENDED: Condvar = Condvar::new();

/// Kept as long as somebody can write to a pipe that this process reads.
pub(crate) struct Printing(());

impl Printing {
    pub(crate) fn begin() -> Self {
        let mut count = count();
        *count = count.saturating_add(1);
        Self(())
    }
}

impl Drop for Printing {
    fn drop(&mut self) {
        let mut count = count();
        *count = count.saturating_sub(1);
        ENDED.notify_all();
    }
}

fn count() -> MutexGuard<'static, usize> {
    COUNT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether there is something that [`run`](crate::run) has started and that can still print,
/// such as an editor that a script has put in the background.
#[must_use]
pub fn are_programs_printing() -> bool {
    *count() > 0
}

/// Wait until nothing that [`run`](crate::run) has started can print any more.
///
/// If this process ended before, the next thing that one of the programs prints would end
/// that program, whatever the user has not saved in it.
pub fn wait_for_programs() {
    let count = ENDED.wait_while(count(), |count| *count > 0);
    drop(count);
}
