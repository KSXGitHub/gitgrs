//! A finger on the screen, which does what the first button of a mouse does.

use super::{State, serial::Serial};
use crate::window_system::{InputEvent, WindowEvent};
use egui::PointerButton;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    protocol::wl_touch::{self, WlTouch},
};

/// Tells fingers apart while they are on the screen.
type FingerId = i32;

pub(super) struct Touch {
    touch: WlTouch,
    /// The finger that points. Others are ignored until it goes up.
    finger: Option<FingerId>,
}

impl Touch {
    pub(super) fn new(touch: WlTouch) -> Self {
        Self {
            touch,
            finger: None,
        }
    }

    pub(super) fn release(&self) {
        if self.touch.version() >= 3 {
            self.touch.release();
        }
    }

    /// The finger went up, or the touch was not meant for the window. The event says which.
    pub(super) fn end(&mut self, event: InputEvent) -> impl Iterator<Item = InputEvent> + use<> {
        let finger = self.finger.take();
        let events = finger.map(|_| [event, InputEvent::PointerLeft]);
        events.into_iter().flatten()
    }

    /// The compositor took a drag over, and will not say when the finger goes up.
    pub(super) fn taken(&mut self) {
        self.finger = None;
    }
}

impl State {
    fn finger_down(&mut self, serial: Serial, finger: FingerId, (left, top): (f64, f64)) {
        let Some(touch) = &mut self.seat.touch else {
            return;
        };
        if touch.finger.is_some() {
            return;
        }
        touch.finger = Some(finger);
        self.seat.note_press(serial);
        self.pointer_moved(left, top);
        self.push_input(InputEvent::ButtonPressed(PointerButton::Primary));
    }

    /// Whether this finger is the one that points.
    fn is_pointing(&self, finger: FingerId) -> bool {
        let touch = self.seat.touch.as_ref();
        touch.is_some_and(|touch| touch.finger == Some(finger))
    }

    fn end_touch(&mut self, event: InputEvent) {
        if let Some(touch) = &mut self.seat.touch {
            let events = touch.end(event);
            self.events.extend(events.map(WindowEvent::Input));
        }
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlTouch,
        event: wl_touch::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down {
                serial, id, x, y, ..
            } => state.finger_down(Serial(serial), id, (x, y)),
            wl_touch::Event::Motion { id, x, y, .. } if state.is_pointing(id) => {
                state.pointer_moved(x, y);
            }
            wl_touch::Event::Up { id, .. } if state.is_pointing(id) => {
                state.end_touch(InputEvent::ButtonReleased(PointerButton::Primary));
            }
            wl_touch::Event::Cancel => {
                state.end_touch(InputEvent::ButtonTaken(PointerButton::Primary));
            }
            _ => {}
        }
    }
}
