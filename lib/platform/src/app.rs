use crate::window::Window;
use egui::Ui;

/// What a window shows.
pub trait App {
    /// Build one frame. egui may ask for the same frame more than once.
    fn frame(&mut self, ui: &mut Ui, window: &mut Window);

    /// Whether the window may close when the user asks it to. An app that has to ask
    /// something first returns `false` and calls `Window::close` later.
    fn may_close(&mut self) -> bool {
        true
    }

    /// A frame panicked, and the window goes on without it.
    fn frame_panicked(&mut self, message: &str) {
        let _ = message;
    }

    /// A link that the user clicked could not be opened.
    fn link_failed(&mut self, uri: &str, reason: &str) {
        let _ = (uri, reason);
    }
}
