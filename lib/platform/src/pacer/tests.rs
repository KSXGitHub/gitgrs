use super::{Pacer, RefreshRate};
use pretty_assertions::assert_eq;
use std::time::{Duration, Instant};

fn milliseconds(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn pacer_after_a_frame(start: Instant) -> Pacer {
    let mut pacer = Pacer::new();
    pacer.set_refresh_rate(RefreshRate(100.0));
    pacer.want_frame_at(start);
    pacer.frame_starts(start);
    pacer
}

#[test]
fn nothing_starts_until_it_is_wanted() {
    let now = Instant::now();
    assert_eq!(Pacer::new().next_start(), None);
    assert_eq!(pacer_after_a_frame(now).next_start(), None);
}

#[test]
fn a_frame_after_a_rest_starts_when_it_is_wanted() {
    let now = Instant::now();
    let mut first = Pacer::new();
    first.want_frame_at(now);
    assert_eq!(first.next_start(), Some(now));
    let mut later = pacer_after_a_frame(now);
    later.want_frame_at(now + milliseconds(50));
    assert_eq!(later.next_start(), Some(now + milliseconds(50)));
}

#[test]
fn a_frame_right_after_another_waits_for_the_monitor() {
    let now = Instant::now();
    let mut pacer = pacer_after_a_frame(now);
    pacer.want_frame_at(now + milliseconds(3));
    assert_eq!(pacer.next_start(), Some(now + milliseconds(10)));
}

#[test]
fn a_picture_that_was_shown_makes_room_for_the_next() {
    let now = Instant::now();
    let mut pacer = pacer_after_a_frame(now);
    pacer.want_frame_at(now);
    pacer.picture_shown();
    assert_eq!(pacer.next_start(), Some(now + milliseconds(5)));
    let late = now + milliseconds(11);
    pacer.frame_starts(late);
    pacer.want_frame_at(late);
    assert_eq!(pacer.next_start(), Some(late + milliseconds(10)));
}

/// The loop wakes up a little late each time. What counts is the monitor, not the last frame.
#[test]
fn late_starts_do_not_add_up() {
    let begin = Instant::now();
    let mut pacer = pacer_after_a_frame(begin);
    for tick in 1..1000 {
        let tick = begin + milliseconds(10) * tick;
        pacer.picture_shown();
        pacer.want_frame_at(tick);
        assert_eq!(pacer.next_start(), Some(tick));
        pacer.frame_starts(tick + Duration::from_micros(100));
    }
}

#[test]
fn the_earliest_wish_counts() {
    let now = Instant::now();
    let mut pacer = pacer_after_a_frame(now);
    for delay in [700, 500, 900] {
        pacer.want_frame_at(now + milliseconds(delay));
    }
    assert_eq!(pacer.next_start(), Some(now + milliseconds(500)));
}

#[test]
fn a_hidden_window_draws_once_a_second() {
    let now = Instant::now();
    let mut pacer = pacer_after_a_frame(now);
    pacer.want_frame_at(now);
    pacer.set_hidden(true);
    assert_eq!(pacer.next_start(), Some(now + milliseconds(1000)));
    pacer.set_hidden(false);
    assert_eq!(pacer.next_start(), Some(now + milliseconds(10)));
}

#[test]
fn the_refresh_rate_follows_the_timings_of_the_mode() {
    let rate = RefreshRate::from_timings(148_500_000, 2200, 1125);
    assert_eq!(rate, Some(RefreshRate(60.0)));
}

#[test]
fn a_mode_without_sensible_timings_has_no_rate() {
    assert_eq!(RefreshRate::from_timings(0, 0, 0), None);
    assert_eq!(RefreshRate::from_timings(0, 1366, 768), None);
    assert_eq!(RefreshRate::from_timings(u32::MAX, 0, 768), None);
}

#[test]
fn an_extreme_rate_is_brought_into_range() {
    assert_eq!(
        RefreshRate::from_timings(u32::MAX, 10, 10),
        Some(RefreshRate(240.0)),
    );
    assert_eq!(
        RefreshRate::from_timings(1000, 10, 10),
        Some(RefreshRate(24.0)),
    );
}

#[test]
fn a_compositor_names_the_rate_in_thousandths() {
    assert_eq!(
        RefreshRate::from_millihertz(59_940),
        Some(RefreshRate(59.94)),
    );
    for nonsense in [0, -60_000] {
        assert_eq!(RefreshRate::from_millihertz(nonsense), None);
    }
}
