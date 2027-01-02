use crate::appearance::PortalSettings;
use egui::{Context, ViewportId};
use rustix::{
    event::{EventfdFlags, eventfd},
    io::{read, write},
};
use std::{
    fmt::{self, Debug, Formatter},
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

#[cfg(test)]
mod tests;

/// Reaches a window from any thread.
///
/// A handle outlives its window. What is asked of a window that has closed is ignored.
#[derive(Clone)]
pub struct WindowHandle {
    shared: Arc<Shared>,
}

struct Shared {
    wake: OwnedFd,
    news: Mutex<News>,
}

/// What other threads have told the window since it last looked.
#[derive(Debug, Default)]
pub(crate) struct News {
    /// When the next frame is wanted.
    pub(crate) frame_at: Option<Instant>,
    pub(crate) is_raised: bool,
    pub(crate) has_new_fonts: bool,
    pub(crate) portal_settings: Option<PortalSettings>,
    pub(crate) failed_links: Vec<FailedLink>,
    /// The windows that need the focus of this one to come to the front.
    pub(crate) token_requests: Vec<WindowHandle>,
    /// What lets this window come to the front.
    pub(crate) activation_token: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FailedLink {
    pub(crate) uri: String,
    pub(crate) reason: String,
}

impl WindowHandle {
    /// Bring the window to the front and give it the focus.
    pub fn raise(&self) {
        self.change_news(|news| news.is_raised = true);
    }

    /// Draw a frame soon.
    pub fn wake(&self) {
        self.want_frame_at(Instant::now());
    }

    pub(crate) fn new() -> io::Result<Self> {
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let news = Mutex::new(News::default());
        Ok(Self {
            shared: Arc::new(Shared { wake, news }),
        })
    }

    /// Whether two handles reach the same window.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    pub(crate) fn want_frame_at(&self, time: Instant) {
        self.change_news(|news| {
            news.frame_at = Some(news.frame_at.map_or(time, |earlier| earlier.min(time)));
        });
    }

    /// Draw a frame whenever egui asks for one.
    pub(crate) fn serve_repaint_requests(&self, context: &Context) {
        let handle = self.clone();
        context.set_request_repaint_callback(move |request| {
            let time = Instant::now().checked_add(request.delay);
            if let Some(time) = time.filter(|_| request.viewport_id == ViewportId::ROOT) {
                handle.want_frame_at(time);
            }
        });
    }

    /// Change what [`Self::take_news`] returns, and wake the window.
    pub(crate) fn change_news(&self, change: impl FnOnce(&mut News)) {
        change(&mut self.news());
        // It fails only when the counter is full, and then the window wakes anyway.
        let _ = write(&self.shared.wake, &1_u64.to_ne_bytes());
    }

    /// Take the news, and sleep until the next ones.
    pub(crate) fn take_news(&self) -> News {
        // It fails only when nothing was told.
        let _ = read(&self.shared.wake, &mut [0; 8]);
        std::mem::take(&mut self.news())
    }

    fn news(&self) -> MutexGuard<'_, News> {
        self.shared
            .news
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl AsFd for WindowHandle {
    /// Readable while there are news.
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.shared.wake.as_fd()
    }
}

impl Debug for WindowHandle {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WindowHandle")
            .finish_non_exhaustive()
    }
}
