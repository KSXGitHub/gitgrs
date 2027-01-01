use super::{EventLoop, refresh_rate};
use crate::{
    app::App,
    devices::{keyboard_layouts, pointer_scrolling},
    error::PlatformError,
    ime::ImeOutput,
    input::Paste,
    surface::Demand,
};
use std::time::Instant;
use x11rb::protocol::{
    Event,
    xproto::{
        ClientMessageEvent, FOCUS_IN_EVENT, FocusInEvent, KEY_PRESS_EVENT, KeyPressEvent,
        NotifyDetail, NotifyMode, PropertyNotifyEvent,
    },
};

impl EventLoop<'_> {
    pub(super) fn dispatch(
        &mut self,
        event: &Event,
        app: &mut dyn App,
    ) -> Result<(), PlatformError> {
        if self.desktop.handle(event)? {
            self.desktop_changed()?;
        }
        self.painter.presenter.handle(event);
        for output in self.ime.handle(event)? {
            match output {
                ImeOutput::Composition(event) => self.input.composed(event),
                ImeOutput::Key(event) => self.type_key(&event)?,
            }
        }
        if let Some(pasted) = self.clipboard.handle(event)? {
            self.input.pasted(pasted.paste, pasted.text);
        }
        self.dispatch_input(event)?;
        self.dispatch_state(event, app)?;
        if self.input.has_events() {
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }

    fn dispatch_input(&mut self, event: &Event) -> Result<(), PlatformError> {
        match event {
            Event::KeyPress(event) | Event::KeyRelease(event) => {
                self.display.note_input(event.time);
                if !self.ime.takes_key(event) {
                    self.type_key(event)?;
                }
            }
            Event::ButtonPress(event) => {
                self.display.note_input(event.time);
                self.surface.pressed(event);
                if let Some(paste) = self.input.button_pressed(event) {
                    self.paste(paste)?;
                }
            }
            Event::ButtonRelease(event) => {
                self.display.note_input(event.time);
                self.input.button_released(event);
            }
            Event::MotionNotify(event) => self.input.pointer_moved((event.event_x, event.event_y)),
            Event::XinputMotion(event) => self.input.pointer_motion(event),
            Event::XinputDeviceChanged(event) => self.input.pointer_replaced(event),
            Event::EnterNotify(event) => {
                let scrolling = pointer_scrolling(self.display)?;
                self.input
                    .pointer_entered((event.event_x, event.event_y), scrolling);
            }
            Event::LeaveNotify(_) => self.input.pointer_left(),
            Event::XkbStateNotify(event) => self.input.modifiers_changed(event),
            Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_) => {
                self.input.set_layouts(keyboard_layouts(self.display));
            }
            _ => {}
        }
        Ok(())
    }

    fn type_key(&mut self, event: &KeyPressEvent) -> Result<(), PlatformError> {
        if event.response_type != KEY_PRESS_EVENT {
            self.input.key_released(event);
        } else if let Some(paste) = self.input.key_pressed(event) {
            self.paste(paste)?;
        }
        Ok(())
    }

    pub(super) fn paste(&mut self, paste: Paste) -> Result<(), PlatformError> {
        if let Some(pasted) = self.clipboard.ask(paste)? {
            self.input.pasted(pasted.paste, pasted.text);
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }

    fn dispatch_state(&mut self, event: &Event, app: &mut dyn App) -> Result<(), PlatformError> {
        let window = self.surface.window();
        match event {
            Event::ConfigureNotify(event) if event.window == window => {
                if self.surface.resized(event) {
                    self.painter.pacer.want_frame_at(Instant::now());
                }
            }
            Event::MapNotify(event) if event.window == window => self.set_mapped(true),
            Event::UnmapNotify(event) if event.window == window => self.set_mapped(false),
            Event::FocusIn(event) | Event::FocusOut(event) => self.focus_changed(event),
            Event::PropertyNotify(event) => self.property_changed(event)?,
            Event::ClientMessage(event) if event.window == window => self.obey(event, app)?,
            Event::RandrScreenChangeNotify(_) => {
                self.painter
                    .pacer
                    .set_refresh_rate(refresh_rate(self.display)?);
            }
            _ => {}
        }
        Ok(())
    }

    fn set_mapped(&mut self, is_mapped: bool) {
        self.surface.set_mapped(is_mapped);
        self.visibility_changed();
    }

    fn visibility_changed(&mut self) {
        self.painter.pacer.set_hidden(self.surface.is_hidden());
        self.painter.pacer.want_frame_at(Instant::now());
    }

    /// A grab, as of a menu of the window manager, leaves the focus where it is.
    fn focus_changed(&mut self, event: &FocusInEvent) {
        let is_focused = event.response_type == FOCUS_IN_EVENT;
        let is_grab = [NotifyMode::GRAB, NotifyMode::UNGRAB].contains(&event.mode);
        let is_about_pointer = event.detail == NotifyDetail::POINTER;
        if is_grab || is_about_pointer || is_focused == self.status.is_focused {
            return;
        }
        self.status.is_focused = is_focused;
        self.input.focus_changed(is_focused);
        self.ime.set_focused(is_focused);
    }

    fn property_changed(&mut self, event: &PropertyNotifyEvent) -> Result<(), PlatformError> {
        let atoms = &self.display.atoms;
        if event.window == self.surface.window() && event.atom == atoms._NET_WM_STATE {
            self.surface.read_states()?;
            self.visibility_changed();
        } else if event.window == self.display.root && event.atom == atoms._NET_SUPPORTED {
            self.surface.read_supported()?;
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }

    fn obey(&mut self, event: &ClientMessageEvent, app: &mut dyn App) -> Result<(), PlatformError> {
        if self.surface.obey(event)? == Demand::Close {
            // An app that panics when it is asked can still be closed.
            self.status.is_closing = self.guarded(app, |app| app.may_close()).unwrap_or(true);
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }
}
