//! The windows of the program. Each has a thread of its own.

#[cfg(test)]
pub(crate) mod testing;

use crate::window::show;
use crossbeam_channel::{Receiver, Sender, unbounded};
use derive_more::{Display, Error, From};
use gitgrs_platform::{PlatformError, WindowHandle};
use gitgrs_settings::Files;
use gitgrs_ui::Start;
use gitgrs_worker::SpawnError;
use std::{
    any::Any,
    collections::BTreeMap,
    io,
    mem::take,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

/// Why a window could not be shown, or closed by itself.
#[derive(Debug, Display, Error, From)]
pub(crate) enum WindowError {
    Platform(PlatformError),
    Threads(SpawnError),
    #[display("cannot start a thread for a window: {_0}")]
    Thread(io::Error),
    #[display("a window went wrong: {_0}")]
    #[from(skip)]
    #[error(ignore)]
    Panicked(String),
}

/// What shows a window, which a test replaces.
pub(crate) trait Screen {
    /// What reaches a window from another thread.
    type Handle: Send + 'static;

    /// Show a window, and return when it has closed.
    fn show(start: Start, seat: Seat<Self::Handle>) -> Result<(), WindowError>;
    /// Have the window look at its seat.
    fn wake(window: &Self::Handle);
    /// Bring the window to the front.
    fn raise(window: &Self::Handle);
}

/// The display of the user.
pub(crate) struct Desktop;

impl Screen for Desktop {
    type Handle = WindowHandle;

    fn show(start: Start, seat: Seat<WindowHandle>) -> Result<(), WindowError> {
        show(start, seat)
    }

    fn wake(window: &WindowHandle) {
        window.wake();
    }

    fn raise(window: &WindowHandle) {
        window.raise();
    }
}

/// What a window has to tell the user at first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Problem {
    pub(crate) title: String,
    pub(crate) text: String,
}

type WindowId = u64;

enum News<Handle> {
    Opened(Handle),
    /// The window shows another repository, or none.
    Shows(Option<PathBuf>),
    /// Another window is asked for.
    Wanted(Start),
    /// Every window is to close.
    Quit,
    Closed(Result<(), WindowError>),
}

/// The place of a window among the others.
pub(crate) struct Seat<Handle> {
    id: WindowId,
    pub(crate) files: Arc<Files>,
    pub(crate) problems: Vec<Problem>,
    news: Sender<(WindowId, News<Handle>)>,
    is_quitting: Arc<AtomicBool>,
}

impl<Handle> Seat<Handle> {
    fn tell(&self, news: News<Handle>) {
        // Nobody listens any more once the program ends.
        drop(self.news.send((self.id, news)));
    }

    /// The window is open, and can be reached.
    pub(crate) fn take(&self, window: Handle) {
        self.tell(News::Opened(window));
    }

    pub(crate) fn shows(&self, repository: Option<PathBuf>) {
        self.tell(News::Shows(repository));
    }

    pub(crate) fn open(&self, repository: Option<PathBuf>) {
        self.tell(News::Wanted(Start {
            repository,
            ..Start::default()
        }));
    }

    pub(crate) fn quit(&self) {
        self.tell(News::Quit);
    }

    /// Whether the window has to close.
    pub(crate) fn is_quitting(&self) -> bool {
        self.is_quitting.load(Ordering::Relaxed)
    }
}

struct OpenWindow<Handle> {
    handle: Option<Handle>,
    repository: Option<PathBuf>,
}

pub(crate) struct Windows<Sys: Screen> {
    files: Arc<Files>,
    /// For the first window to tell.
    problems: Vec<Problem>,
    sender: Sender<(WindowId, News<Sys::Handle>)>,
    news: Receiver<(WindowId, News<Sys::Handle>)>,
    is_quitting: Arc<AtomicBool>,
    open: BTreeMap<WindowId, OpenWindow<Sys::Handle>>,
    opened: WindowId,
}

impl<Sys: Screen> Windows<Sys> {
    pub(crate) fn new(files: Arc<Files>, problems: Vec<Problem>) -> Self {
        let (sender, news) = unbounded();
        Self {
            files,
            problems,
            sender,
            news,
            is_quitting: Arc::default(),
            open: BTreeMap::new(),
            opened: 0,
        }
    }

    /// Show the windows, and return what went wrong once the last one has closed.
    pub(crate) fn run(mut self, starts: Vec<Start>) -> Vec<WindowError> {
        let mut failures = Vec::new();
        for start in starts {
            failures.extend(self.show(start).err());
        }
        while !self.open.is_empty() {
            // It cannot fail, as this thread has a sender itself.
            let Ok((id, news)) = self.news.recv() else {
                break;
            };
            failures.extend(self.hear(id, news).err());
        }
        failures
    }

    fn hear(&mut self, id: WindowId, news: News<Sys::Handle>) -> Result<(), WindowError> {
        match news {
            News::Opened(handle) => {
                if self.is_quitting.load(Ordering::Relaxed) {
                    Sys::wake(&handle);
                }
                if let Some(window) = self.open.get_mut(&id) {
                    window.handle = Some(handle);
                }
            }
            News::Shows(repository) => {
                if let Some(window) = self.open.get_mut(&id) {
                    window.repository = repository;
                }
            }
            News::Wanted(start) => return self.show(start),
            News::Quit => {
                self.is_quitting.store(true, Ordering::Relaxed);
                let windows = self.open.values();
                windows
                    .filter_map(|window| window.handle.as_ref())
                    .for_each(Sys::wake);
            }
            News::Closed(result) => {
                self.open.remove(&id);
                return result;
            }
        }
        Ok(())
    }

    /// Bring the window of a repository to the front, or open one.
    fn show(&mut self, start: Start) -> Result<(), WindowError> {
        let mut windows = self.open.values();
        let same = start
            .repository
            .as_ref()
            .and_then(|wanted| windows.find(|window| window.repository.as_ref() == Some(wanted)));
        if let Some(window) = same {
            window.handle.iter().for_each(Sys::raise);
            return Ok(());
        }
        self.opened = self.opened.saturating_add(1);
        let id = self.opened;
        let window = OpenWindow {
            handle: None,
            repository: start.repository.clone(),
        };
        let seat = Seat {
            id,
            files: Arc::clone(&self.files),
            problems: take(&mut self.problems),
            news: self.sender.clone(),
            is_quitting: Arc::clone(&self.is_quitting),
        };
        let news = self.sender.clone();
        thread::Builder::new()
            .name(format!("gitgrs-window-{id}"))
            .spawn(move || {
                let shown = catch_unwind(AssertUnwindSafe(|| Sys::show(start, seat)));
                let result = shown.unwrap_or_else(|panic| Err(WindowError::of_panic(&*panic)));
                drop(news.send((id, News::Closed(result))));
            })?;
        self.open.insert(id, window);
        Ok(())
    }
}

impl WindowError {
    fn of_panic(panic: &(dyn Any + Send)) -> Self {
        let text = panic.downcast_ref::<&str>().map(ToString::to_string);
        let text = text.or_else(|| panic.downcast_ref::<String>().cloned());
        Self::Panicked(text.unwrap_or_else(|| "unknown error".to_owned()))
    }
}

#[cfg(test)]
mod tests;
