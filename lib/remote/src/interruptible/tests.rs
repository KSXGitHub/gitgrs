use super::{POLL_INTERVAL, interruptible};
use crate::RemoteError;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    thread,
    time::{Duration, Instant},
};

#[test]
fn work_may_take_its_time() {
    let work = || {
        thread::sleep(POLL_INTERVAL * 3);
        7
    };
    let outcome = interruptible(&Cancel::default(), work);
    assert_eq!(outcome.expect("the value"), 7);
}

#[test]
fn work_that_cannot_be_cancelled_is_left_behind() {
    let cancel = Cancel::default();
    cancel.cancel();
    let start = Instant::now();
    let outcome = interruptible(&cancel, || thread::sleep(Duration::from_secs(5)));
    assert!(
        matches!(outcome, Err(RemoteError::Cancelled)),
        "{outcome:?}",
    );
    assert!(start.elapsed() < Duration::from_secs(1));
}
