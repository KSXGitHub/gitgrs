use super::{InstalledFonts, Wanted, marks::StandInSource};
use crate::handle::WindowHandle;
use egui::epaint::text::{FallbackRequest, FontInsert, FontProvider};
use std::{
    collections::BTreeSet,
    mem::take,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
};

#[cfg(test)]
mod tests;

/// Looks for fonts without holding up the frame that lacks them.
#[derive(Clone)]
pub(crate) struct BackgroundFonts {
    shared: Arc<Shared>,
}

struct Shared {
    /// Empty until a character without a font makes the directories worth reading.
    fonts: OnceLock<Arc<InstalledFonts>>,
    load: fn() -> Arc<InstalledFonts>,
    queue: Mutex<Queue>,
    window: WindowHandle,
}

#[derive(Default)]
struct Queue {
    wanted: BTreeSet<Wanted>,
    has_searcher: bool,
}

impl BackgroundFonts {
    /// The window is told when there are new fonts, and has to set its font providers
    /// again for egui to ask for them.
    pub(crate) fn new(load: fn() -> Arc<InstalledFonts>, window: WindowHandle) -> Self {
        Self {
            shared: Arc::new(Shared {
                fonts: OnceLock::new(),
                load,
                queue: Mutex::default(),
                window,
            }),
        }
    }
}

impl FontProvider for BackgroundFonts {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        self.stand_in(Wanted::character(request)?)
    }
}

impl StandInSource for BackgroundFonts {
    fn stand_in(&self, wanted: Wanted) -> Option<FontInsert> {
        let known = self
            .shared
            .fonts
            .get()
            .and_then(|fonts| fonts.known(&wanted));
        if let Some(known) = known {
            return known;
        }
        let mut queue = self.shared.queue();
        queue.wanted.insert(wanted);
        if !queue.has_searcher {
            let shared = Arc::clone(&self.shared);
            queue.has_searcher = thread::Builder::new()
                .name("fonts".to_owned())
                .spawn(move || shared.search())
                .is_ok();
        }
        None
    }
}

impl Shared {
    /// Search until nothing is wanted any more.
    fn search(&self) {
        let fonts = self.fonts.get_or_init(self.load);
        while let Some(wanted) = self.take_wanted() {
            if fonts.search(&wanted) {
                self.window.change_news(|news| news.has_new_fonts = true);
            }
        }
    }

    fn take_wanted(&self) -> Option<BTreeSet<Wanted>> {
        let mut queue = self.queue();
        queue.has_searcher = !queue.wanted.is_empty();
        queue.has_searcher.then(|| take(&mut queue.wanted))
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
