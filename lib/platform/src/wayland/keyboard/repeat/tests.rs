use super::{LEAST_INTERVAL, Repeat};
use kbvm::Keycode;
use pretty_assertions::assert_eq;
use std::time::{Duration, Instant};

const KEY: Keycode = Keycode::from_evdev(30);
const OTHER: Keycode = Keycode::from_evdev(31);

fn repeat(rate: i32, delay: i32) -> Repeat {
    let mut repeat = Repeat::default();
    repeat.set_rhythm(rate, delay);
    repeat
}

#[test]
fn a_key_writes_again_after_the_delay_and_then_at_its_rate() {
    let start = Instant::now();
    let mut repeat = repeat(25, 600);
    repeat.start(KEY, start);
    let first = start + Duration::from_millis(600);
    assert_eq!(repeat.deadline(), Some(first));
    assert_eq!(repeat.due(first - Duration::from_millis(1)), None);
    assert_eq!(repeat.due(first), Some(KEY));
    assert_eq!(repeat.deadline(), Some(first + Duration::from_millis(40)));
}

/// A window that was busy for a second does not write 25 characters at once.
#[test]
fn what_was_missed_is_not_made_up_for() {
    let start = Instant::now();
    let mut repeat = repeat(25, 600);
    repeat.start(KEY, start);
    let late = start + Duration::from_secs(2);
    assert_eq!(repeat.due(late), Some(KEY));
    assert_eq!(repeat.due(late), None);
}

#[test]
fn only_the_key_that_repeats_stops_it() {
    let mut repeat = repeat(25, 600);
    repeat.start(KEY, Instant::now());
    repeat.stop_key(OTHER);
    assert!(repeat.deadline().is_some());
    repeat.stop_key(KEY);
    assert_eq!(repeat.deadline(), None);
}

#[test]
fn a_rate_of_nothing_turns_it_off() {
    for rate in [0, -1, i32::MIN] {
        let mut repeat = repeat(rate, 600);
        repeat.start(KEY, Instant::now());
        assert_eq!(repeat.deadline(), None);
    }
}

#[test]
fn a_rate_that_no_window_keeps_up_with_is_lowered() {
    let start = Instant::now();
    let mut repeat = repeat(i32::MAX, i32::MIN);
    repeat.start(KEY, start);
    assert_eq!(repeat.due(start), Some(KEY));
    assert_eq!(repeat.deadline(), Some(start + LEAST_INTERVAL));
}
