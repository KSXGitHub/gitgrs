//! The devices of a user.

use super::{
    State,
    keyboard::Keyboard,
    outputs::GlobalName,
    pointer::{Cursor, Pointer},
    serial::Serial,
    text_input::TextInput,
    touch::Touch,
};
use crate::window_system::{InputEvent, WindowEvent};
use egui::PointerButton;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{
        wl_registry::WlRegistry,
        wl_seat::{self, Capability, WlSeat},
    },
};

/// The newest version that is made use of.
const VERSION: u32 = 9;

/// The devices of the first user. A computer with two users who share a screen has more.
#[derive(Default)]
pub(super) struct Seat {
    seat: Option<(GlobalName, WlSeat)>,
    pub(super) pointer: Option<Pointer>,
    pub(super) keyboard: Option<Keyboard>,
    pub(super) touch: Option<Touch>,
    pub(super) text_input: Option<TextInput>,
    /// The last press of a button, which lets the compositor take over a drag.
    last_press: Option<Serial>,
    /// The last press of a button or a key, which lets the window copy a text.
    last_input: Option<Serial>,
}

impl Seat {
    pub(super) fn is(&self, name: GlobalName) -> bool {
        self.seat.as_ref().is_some_and(|(seat, _)| *seat == name)
    }

    /// What a request needs that hands a drag over. `None` before the first press.
    pub(super) fn drag(&self) -> Option<(&WlSeat, Serial)> {
        let (_, seat) = self.seat.as_ref()?;
        Some((seat, self.last_press?))
    }

    pub(super) fn note_press(&mut self, serial: Serial) {
        self.last_press = Some(serial);
        self.last_input = Some(serial);
    }

    pub(super) fn note_key(&mut self, serial: Serial) {
        self.last_input = Some(serial);
    }

    /// What a request needs that the user caused. `None` before they did anything.
    pub(super) fn cause(&self) -> Option<(&WlSeat, Serial)> {
        let (_, seat) = self.seat.as_ref()?;
        Some((seat, self.last_input?))
    }

    /// The last thing that the user did in the window.
    pub(super) fn last_input(&self) -> Option<Serial> {
        self.last_input
    }
}

impl State {
    /// Take the devices of a user, unless there is one already.
    pub(super) fn add_seat(&mut self, registry: &WlRegistry, name: GlobalName, version: u32) {
        if self.seat.seat.is_some() {
            return;
        }
        let seat = registry.bind(name.0, version.min(VERSION), &self.queue, ());
        let [clipboard, primary] = self.globals.clipboards.devices(&seat, &self.queue);
        self.clipboard.set_devices(clipboard, primary);
        let text_inputs = self.globals.text_inputs.as_ref();
        self.seat.text_input = text_inputs
            .map(|manager| manager.get_text_input(&seat, &self.queue, ()))
            .map(TextInput::new);
        self.seat.seat = Some((name, seat));
    }

    /// Forget the devices of a user who is gone.
    pub(super) fn remove_seat(&mut self) {
        self.remove_pointer();
        self.remove_keyboard();
        self.remove_touch();
        self.clipboard.set_devices(None, None);
        self.seat.text_input.iter().for_each(TextInput::destroy);
        if let Some((_, seat)) = std::mem::take(&mut self.seat).seat
            && seat.version() >= 5
        {
            seat.release();
        }
    }

    fn remove_pointer(&mut self) {
        if let Some(mut pointer) = self.seat.pointer.take() {
            self.events.extend(pointer.leave().map(WindowEvent::Input));
            pointer.release();
        }
    }

    fn remove_touch(&mut self) {
        if let Some(mut touch) = self.seat.touch.take() {
            let taken = touch.end(InputEvent::ButtonTaken(PointerButton::Primary));
            self.events.extend(taken.map(WindowEvent::Input));
            touch.release();
        }
    }

    fn remove_keyboard(&mut self) {
        if let Some(mut keyboard) = self.seat.keyboard.take() {
            self.push_input(keyboard.left());
            keyboard.release();
            self.update_focus();
        }
    }

    pub(super) fn push_input(&mut self, event: InputEvent) {
        self.events.push_back(WindowEvent::Input(event));
    }

    /// Follow the focus, which the compositor tells in two ways. Without a keyboard, the
    /// window that looks active has it.
    pub(super) fn update_focus(&mut self) {
        let is_focused = match &self.seat.keyboard {
            Some(keyboard) => keyboard.is_focused(),
            None => self.surface.states().is_active,
        };
        if is_focused != self.status.is_focused {
            self.status.is_focused = is_focused;
            if is_focused {
                self.note_focus();
            }
            self.events.push_back(WindowEvent::FocusChanged(is_focused));
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        else {
            return;
        };
        match capabilities.contains(Capability::Pointer) {
            true if state.seat.pointer.is_none() => {
                let pointer = seat.get_pointer(queue, ());
                let cursor = Cursor::new(state.globals.cursors.as_ref(), &pointer, queue);
                state.seat.pointer = Some(Pointer::new(pointer, cursor));
            }
            true => {}
            false => state.remove_pointer(),
        }
        match capabilities.contains(Capability::Keyboard) {
            true if state.seat.keyboard.is_none() => {
                state.seat.keyboard = Some(Keyboard::new(seat.get_keyboard(queue, ())));
                state.update_focus();
            }
            true => {}
            false => state.remove_keyboard(),
        }
        match capabilities.contains(Capability::Touch) {
            true if state.seat.touch.is_none() => {
                state.seat.touch = Some(Touch::new(seat.get_touch(queue, ())));
            }
            true => {}
            false => state.remove_touch(),
        }
    }
}
