use super::{
    super::tests::{IN_NEITHER, ONLY_IN_HACK, ask, font_of_egui},
    BackgroundFonts,
};
use crate::{fonts::InstalledFonts, handle::WindowHandle};
use fontdb::Database;
use pretty_assertions::assert_eq;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    sync::Arc,
    thread::sleep,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(10);

fn hack() -> Arc<InstalledFonts> {
    let load = |database: &mut Database| database.load_font_data(font_of_egui("Hack"));
    Arc::new(InstalledFonts::new(load))
}

fn start() -> (BackgroundFonts, WindowHandle) {
    let window = WindowHandle::new().unwrap();
    (BackgroundFonts::new(hack, window.clone()), window)
}

fn is_told_within(window: &WindowHandle, patience: Duration) -> bool {
    let timeout = Timespec::try_from(patience).unwrap();
    let mut source = [PollFd::new(window, PollFlags::IN)];
    poll(&mut source, Some(&timeout)).unwrap() > 0
}

#[test]
fn the_window_is_told_when_there_is_a_font() {
    let (fonts, window) = start();
    assert!(ask(&fonts, ONLY_IN_HACK).is_none(), "it does not wait");
    assert!(is_told_within(&window, PATIENCE));
    assert!(window.take_news().has_new_fonts);
    assert!(ask(&fonts, ONLY_IN_HACK).is_some());
}

/// A frame that changes nothing costs a repaint of everything.
#[test]
fn a_search_without_a_result_draws_no_frame() {
    let (fonts, window) = start();
    assert!(ask(&fonts, IN_NEITHER).is_none());
    let deadline = Instant::now() + PATIENCE;
    while fonts.shared.queue().has_searcher {
        assert!(Instant::now() < deadline, "the search does not end");
        sleep(Duration::from_millis(1));
    }
    assert!(!is_told_within(&window, Duration::ZERO));
    assert!(ask(&fonts, IN_NEITHER).is_none());
    assert_eq!(fonts.shared.queue().wanted.len(), 0, "it is known");
}

#[test]
fn a_later_character_is_searched_for_as_well() {
    let (fonts, window) = start();
    for character in [ONLY_IN_HACK, 'Ж'] {
        ask(&fonts, character);
    }
    assert!(is_told_within(&window, PATIENCE));
    window.take_news();
    let deadline = Instant::now() + PATIENCE;
    while ask(&fonts, 'Ж').is_none() {
        assert!(
            Instant::now() < deadline,
            "the second character is forgotten",
        );
        sleep(Duration::from_millis(1));
    }
}
