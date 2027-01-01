use super::WindowHandle;
use egui::{Context, RawInput};
use pretty_assertions::assert_eq;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::time::{Duration, Instant};

fn is_woken(handle: &WindowHandle) -> bool {
    let mut source = [PollFd::new(handle, PollFlags::IN)];
    poll(&mut source, Some(&Timespec::default())).unwrap() > 0
}

#[test]
fn news_wake_the_window_until_they_are_taken() {
    let handle = WindowHandle::new().unwrap();
    assert!(!is_woken(&handle));
    handle.clone().raise();
    handle.raise();
    assert!(is_woken(&handle));
    assert!(handle.take_news().is_raised);
    assert!(!is_woken(&handle));
    assert!(!handle.take_news().is_raised);
}

#[test]
fn the_earliest_frame_counts() {
    let handle = WindowHandle::new().unwrap();
    let now = Instant::now();
    let [soon, late] = [1, 2].map(|seconds| now + Duration::from_secs(seconds));
    handle.want_frame_at(late);
    handle.want_frame_at(soon);
    handle.want_frame_at(late);
    assert_eq!(handle.take_news().frame_at, Some(soon));
    assert_eq!(handle.take_news().frame_at, None);
}

#[test]
fn egui_asks_for_frames_from_any_thread() {
    let handle = WindowHandle::new().unwrap();
    let context = Context::default();
    handle.serve_repaint_requests(&context);
    // egui asks for a few frames by itself in the beginning.
    for _ in 0..3 {
        context
            .run_ui(RawInput::default(), |_| {})
            .drop_without_applying_deltas();
    }
    handle.take_news();
    let before = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| context.request_repaint_after(Duration::from_secs(5)));
    });
    let wanted = handle.take_news().frame_at.unwrap() - before;
    assert!(wanted > Duration::from_secs(4), "{wanted:?}");
    assert!(wanted < Duration::from_secs(9), "{wanted:?}");
}
