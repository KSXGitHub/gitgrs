use super::{State, scale::SurfaceScale, serial::Serial};
use crate::{pointer_theme::PointerTheme, window_system::InputEvent};
use cursor::Cursor;
use egui::{CursorIcon, PointerButton};
use scroll::Scroll;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::wl_pointer::{self, ButtonState, WlPointer},
};

mod cursor;
mod scroll;

pub(super) struct Pointer {
    pointer: WlPointer,
    /// The buttons that are down.
    held: Vec<PointerButton>,
    scroll: Scroll,
    cursor: Cursor,
}

impl Pointer {
    pub(super) fn new(pointer: WlPointer, cursor: Cursor) -> Self {
        Self {
            pointer,
            held: Vec::new(),
            scroll: Scroll::default(),
            cursor,
        }
    }

    pub(super) fn release(&mut self) {
        self.cursor.release();
        if self.pointer.version() >= 3 {
            self.pointer.release();
        }
    }

    pub(super) fn show_cursor(&mut self, icon: CursorIcon) {
        self.cursor.show(icon, &self.pointer);
    }

    pub(super) fn set_theme(&mut self, theme: PointerTheme) {
        self.cursor.set_theme(theme, &self.pointer);
    }

    pub(super) fn set_scale(&mut self, scale: SurfaceScale) {
        self.cursor.set_scale(scale, &self.pointer);
    }

    /// The compositor took a drag over, and will not say when the button goes up.
    pub(super) fn taken(&mut self) {
        self.held.clear();
    }

    fn button_changed(&mut self, button: PointerButton, state: ButtonState) -> InputEvent {
        self.held.retain(|held| *held != button);
        match state {
            ButtonState::Pressed => {
                self.held.push(button);
                InputEvent::ButtonPressed(button)
            }
            _ => InputEvent::ButtonReleased(button),
        }
    }

    /// The pointer left the window, or there is none any more. While the user holds a button
    /// down, this happens only when the compositor has taken the button over.
    pub(super) fn leave(&mut self) -> impl Iterator<Item = InputEvent> {
        self.scroll = Scroll::default();
        self.cursor.left();
        self.held
            .drain(..)
            .map(InputEvent::ButtonTaken)
            .chain([InputEvent::PointerLeft])
    }
}

impl State {
    pub(super) fn pointer_moved(&mut self, left: f64, top: f64) {
        let position = self.surface.scale().pixel_position(left, top);
        self.push_input(InputEvent::PointerMoved(position));
    }

    fn pointer_left(&mut self) {
        let events: Vec<_> = self
            .seat
            .pointer
            .iter_mut()
            .flat_map(Pointer::leave)
            .collect();
        events.into_iter().for_each(|event| self.push_input(event));
    }

    fn button_changed(&mut self, serial: Serial, button: u32, state: ButtonState) {
        if state == ButtonState::Pressed {
            self.seat.note_press(serial);
        }
        let pointer = self.seat.pointer.as_mut();
        let event = pointer
            .zip(pointer_button(button))
            .map(|(pointer, button)| pointer.button_changed(button, state));
        event.into_iter().for_each(|event| self.push_input(event));
    }

    fn scrolled(&mut self) {
        let pointer = self.seat.pointer.as_mut();
        let delta = pointer.and_then(|pointer| pointer.scroll.finish());
        delta
            .into_iter()
            .for_each(|delta| self.push_input(InputEvent::Scrolled(delta)));
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                if let Some(pointer) = &mut state.seat.pointer {
                    pointer.cursor.entered(Serial(serial), &pointer.pointer);
                }
                state.pointer_moved(surface_x, surface_y);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => state.pointer_moved(surface_x, surface_y),
            wl_pointer::Event::Leave { .. } => state.pointer_left(),
            wl_pointer::Event::Button {
                serial,
                button,
                state: WEnum::Value(button_state),
                ..
            } => state.button_changed(Serial(serial), button, button_state),
            wl_pointer::Event::Frame => state.scrolled(),
            _ => {
                if let Some(pointer) = &mut state.seat.pointer {
                    pointer.scroll.take(&event);
                }
                // Older devices do not say which events belong together.
                if proxy.version() < wl_pointer::EVT_FRAME_SINCE {
                    state.scrolled();
                }
            }
        }
    }
}

/// The buttons by their codes in `linux/input-event-codes.h`.
fn pointer_button(code: u32) -> Option<PointerButton> {
    Some(match code {
        0x110 => PointerButton::Primary,
        0x111 => PointerButton::Secondary,
        0x112 => PointerButton::Middle,
        0x113 => PointerButton::Extra1,
        0x114 => PointerButton::Extra2,
        _ => return None,
    })
}
