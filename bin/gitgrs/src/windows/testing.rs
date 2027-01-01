//! A window's view of the other windows, for the tests of a window.

use super::{News, Seat, WindowId};
use crossbeam_channel::{Receiver, unbounded};
use gitgrs_settings::Files;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Stands for all the other windows.
pub(crate) struct Others {
    news: Receiver<(WindowId, News<()>)>,
    is_quitting: Arc<AtomicBool>,
}

/// What a window has told the others.
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Told {
    pub(crate) shown: Vec<Option<PathBuf>>,
    pub(crate) wanted: Vec<Option<PathBuf>>,
    pub(crate) quits: bool,
}

/// A seat in a program without a window.
pub(crate) fn seat(files: Arc<Files>, problems: &[&str]) -> (Seat<()>, Others) {
    let (sender, news) = unbounded();
    let is_quitting = Arc::new(AtomicBool::new(false));
    let seat = Seat {
        id: 1,
        files,
        problems: problems.iter().map(ToString::to_string).collect(),
        news: sender,
        is_quitting: Arc::clone(&is_quitting),
    };
    (seat, Others { news, is_quitting })
}

impl Others {
    /// What was told since the last call.
    pub(crate) fn told(&self) -> Told {
        let mut told = Told::default();
        for (_, news) in self.news.try_iter() {
            match news {
                News::Shows(repository) => told.shown.push(repository),
                News::Wanted(start) => told.wanted.push(start.repository),
                News::Quit => told.quits = true,
                News::Opened(()) | News::Closed(_) => {}
            }
        }
        told
    }

    pub(crate) fn quit(&self) {
        self.is_quitting.store(true, Ordering::Relaxed);
    }
}
