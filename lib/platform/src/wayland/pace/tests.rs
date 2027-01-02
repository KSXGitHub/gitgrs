use super::{PATIENCE, Pace};
use pretty_assertions::assert_eq;
use std::time::{Duration, Instant};

#[test]
fn a_window_that_waits_too_long_for_its_picture_is_hidden() {
    let start = Instant::now();
    let mut pace = Pace::default();
    assert!(
        !pace.becomes_overdue(start + PATIENCE),
        "nothing to wait for",
    );
    pace.handed_over(start);
    let deadline = start + PATIENCE;
    assert_eq!(pace.deadline(), Some(deadline));
    assert!(!pace.becomes_overdue(deadline - Duration::from_millis(1)));
    assert!(!pace.is_overdue());
    assert!(pace.becomes_overdue(deadline));
    assert!(!pace.becomes_overdue(deadline), "told only once");
    assert!(pace.is_overdue() && pace.is_waiting());
    assert_eq!(pace.deadline(), None);
    assert!(pace.shown(), "it was hidden");
    assert!(!pace.is_overdue() && !pace.is_waiting());
}

#[test]
fn a_picture_that_is_shown_in_time_says_nothing() {
    let start = Instant::now();
    let mut pace = Pace::default();
    pace.handed_over(start);
    assert!(!pace.shown());
    assert_eq!(pace.deadline(), None);
}
