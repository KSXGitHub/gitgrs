use super::EventLoop;
use crate::{
    app::App,
    clipboard::Paste,
    error::PlatformError,
    window_system::{InputEvent, WindowEvent},
};
use std::time::Instant;

impl EventLoop<'_> {
    pub(super) fn dispatch(
        &mut self,
        event: WindowEvent,
        app: &mut dyn App,
    ) -> Result<(), PlatformError> {
        match event {
            WindowEvent::Input(event) => self.take_input(event)?,
            WindowEvent::FocusChanged(is_focused) => {
                self.status.is_focused = is_focused;
                self.input.focus_changed(is_focused);
            }
            WindowEvent::StateChanged => {
                self.painter.pacer.set_hidden(self.system.is_hidden());
                self.painter.pacer.want_frame_at(Instant::now());
            }
            WindowEvent::DesktopChanged => self.desktop_changed()?,
            WindowEvent::RefreshRateChanged(rate) => self.painter.pacer.set_refresh_rate(rate),
            WindowEvent::PictureShown => self.painter.pacer.picture_shown(),
            WindowEvent::CloseRequested => {
                // An app that panics when it is asked can still be closed.
                self.status.is_closing = self.guarded(app, |app| app.may_close()).unwrap_or(true);
                self.painter.pacer.want_frame_at(Instant::now());
            }
        }
        if self.input.has_events() {
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }

    fn take_input(&mut self, event: InputEvent) -> Result<(), PlatformError> {
        match self.input.handle(event) {
            Some(paste) => self.paste(paste),
            None => Ok(()),
        }
    }

    pub(super) fn paste(&mut self, paste: Paste) -> Result<(), PlatformError> {
        if let Some(pasted) = self.system.ask(paste)? {
            self.input.pasted(pasted);
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }
}
