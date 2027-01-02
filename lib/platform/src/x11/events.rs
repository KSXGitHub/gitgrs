//! Turns the events of X into those of the event loop.

use super::{
    X11Window,
    devices::{key_state, keyboard_layouts, pointer_scrolling},
    ime::ImeOutput,
    monitors::refresh_rate,
    surface::Demand,
};
use crate::{
    error::PlatformError,
    keyboard::modifiers,
    window_system::{InputEvent, WindowEvent},
};
use kbvm::ModifierMask;
use std::sync::Arc;
use x11rb::protocol::{
    Event,
    xproto::{
        ButtonPressEvent, FOCUS_IN_EVENT, FocusInEvent, KEY_PRESS_EVENT, KeyPressEvent,
        NotifyDetail, NotifyMode, PropertyNotifyEvent,
    },
};

impl X11Window<'_> {
    /// Take an event of X, and queue what it means to the event loop.
    pub(super) fn translate(&mut self, event: &Event) -> Result<(), PlatformError> {
        if self.desktop.handle(event)? {
            self.events.push_back(WindowEvent::DesktopChanged);
        }
        self.presenter.handle(event);
        for output in self.ime.handle(event)? {
            match output {
                ImeOutput::Composition(event) => self.push_input(InputEvent::Composed(event)),
                ImeOutput::Key(event) => self.type_key(&event),
            }
        }
        if let Some(pasted) = self.clipboard.handle(event)? {
            self.push_input(InputEvent::Pasted(pasted));
        }
        self.translate_input(event)?;
        self.translate_state(event)
    }

    fn push_input(&mut self, event: InputEvent) {
        self.events.push_back(WindowEvent::Input(event));
    }

    fn translate_input(&mut self, event: &Event) -> Result<(), PlatformError> {
        match event {
            Event::KeyPress(event) | Event::KeyRelease(event) => {
                self.display.note_input(event.time);
                if !self.ime.takes_key(event) {
                    self.type_key(event);
                }
            }
            Event::ButtonPress(event) => {
                self.display.note_input(event.time);
                self.surface.pressed(event);
                self.point(event);
                let pressed = self.pointer.button_pressed(event);
                pressed.into_iter().for_each(|event| self.push_input(event));
            }
            Event::ButtonRelease(event) => {
                self.display.note_input(event.time);
                self.push_input(moved((event.event_x, event.event_y)));
                let released = self.pointer.button_released(event);
                released
                    .into_iter()
                    .for_each(|event| self.push_input(event));
            }
            Event::MotionNotify(event) => self.push_input(moved((event.event_x, event.event_y))),
            Event::XinputMotion(event) => {
                let pixel = |coordinate: i32| (coordinate >> 16) as i16;
                self.push_input(moved((pixel(event.event_x), pixel(event.event_y))));
                let scrolled = self.pointer.scrolled(event);
                scrolled
                    .into_iter()
                    .for_each(|delta| self.push_input(InputEvent::Scrolled(delta)));
            }
            Event::XinputDeviceChanged(event) => self.pointer.replaced(event),
            Event::EnterNotify(event) => {
                self.pointer.set_scrolling(pointer_scrolling(self.display)?);
                self.push_input(moved((event.event_x, event.event_y)));
            }
            Event::LeaveNotify(_) => self.push_input(InputEvent::PointerLeft),
            Event::XkbStateNotify(event) => {
                let held = ModifierMask(u32::from(u16::from(event.mods)));
                self.push_input(InputEvent::ModifiersChanged(modifiers(held)));
            }
            Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_) => {
                let layouts = Arc::new(keyboard_layouts(self.display));
                self.push_input(InputEvent::LayoutsChanged(layouts));
            }
            _ => {}
        }
        Ok(())
    }

    fn type_key(&mut self, event: &KeyPressEvent) {
        let state = key_state(event.detail, event.state);
        self.push_input(match event.response_type {
            KEY_PRESS_EVENT => InputEvent::KeyPressed(state),
            _ => InputEvent::KeyReleased(state),
        });
    }

    /// Tell where the pointer is and which modifiers are held when a button goes down.
    fn point(&mut self, event: &ButtonPressEvent) {
        self.push_input(moved((event.event_x, event.event_y)));
        let held = key_state(event.detail, event.state).modifiers();
        self.push_input(InputEvent::ModifiersChanged(held));
    }

    fn translate_state(&mut self, event: &Event) -> Result<(), PlatformError> {
        let window = self.surface.window();
        match event {
            Event::ConfigureNotify(event) if event.window == window => {
                if self.surface.resized(event) {
                    self.events.push_back(WindowEvent::StateChanged);
                }
            }
            Event::MapNotify(event) if event.window == window => self.set_mapped(true),
            Event::UnmapNotify(event) if event.window == window => self.set_mapped(false),
            Event::FocusIn(event) | Event::FocusOut(event) => self.focus_changed(event),
            Event::PropertyNotify(event) => self.property_changed(event)?,
            Event::ClientMessage(event) if event.window == window => {
                if self.surface.obey(event)? == Demand::Close {
                    self.events.push_back(WindowEvent::CloseRequested);
                }
            }
            Event::RandrScreenChangeNotify(_) => {
                let rate = refresh_rate(self.display)?;
                self.events.push_back(WindowEvent::RefreshRateChanged(rate));
            }
            _ => {}
        }
        Ok(())
    }

    fn set_mapped(&mut self, is_mapped: bool) {
        self.surface.set_mapped(is_mapped);
        self.events.push_back(WindowEvent::StateChanged);
    }

    /// A grab, as of a menu of the window manager, leaves the focus where it is.
    fn focus_changed(&mut self, event: &FocusInEvent) {
        let is_focused = event.response_type == FOCUS_IN_EVENT;
        let is_grab = [NotifyMode::GRAB, NotifyMode::UNGRAB].contains(&event.mode);
        let is_about_pointer = event.detail == NotifyDetail::POINTER;
        if is_grab || is_about_pointer || is_focused == self.ime.is_focused() {
            return;
        }
        self.ime.set_focused(is_focused);
        self.events.push_back(WindowEvent::FocusChanged(is_focused));
    }

    fn property_changed(&mut self, event: &PropertyNotifyEvent) -> Result<(), PlatformError> {
        let atoms = &self.display.atoms;
        if event.window == self.surface.window() && event.atom == atoms._NET_WM_STATE {
            self.surface.read_states()?;
            self.events.push_back(WindowEvent::StateChanged);
        } else if event.window == self.display.root && event.atom == atoms._NET_SUPPORTED {
            self.surface.read_supported()?;
            self.events.push_back(WindowEvent::StateChanged);
        }
        Ok(())
    }
}

fn moved(pixel: (i16, i16)) -> InputEvent {
    InputEvent::PointerMoved(pixel.into())
}
