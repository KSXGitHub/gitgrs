use super::{State, globals::Plugged, surface::TestSurface};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{fs::File, io::Write, os::fd::AsFd};
use wayland_protocols::wp::cursor_shape::v1::server::{
    wp_cursor_shape_device_v1::{self, Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::{self, WpCursorShapeManagerV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, WEnum,
    protocol::{
        wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
        wl_pointer::{self, ButtonState, WlPointer},
        wl_seat::{Capability, WlSeat},
        wl_surface::WlSurface,
        wl_touch::{self, WlTouch},
    },
};

/// An English and a Russian layout, in which a few keys are enough.
pub(crate) const KEYMAP: &str = r#"
xkb_keymap {
  xkb_keycodes { <LFSH> = 50; <AC01> = 38; <AB03> = 54; <AB04> = 55; <RTRN> = 36; };
  xkb_types {
    type "ONE_LEVEL" { modifiers = none; };
    type "ALPHABETIC" { modifiers = Shift+Lock; map[Shift] = 2; map[Lock] = 2; };
  };
  xkb_compat { };
  xkb_symbols {
    key <LFSH> { repeat = No, [ Shift_L ] };
    key <RTRN> { [ Return ] };
    key <AB04> { [ v, V ] };
    key <AC01> { repeat = Yes, type = "ALPHABETIC",
      symbols[Group1] = [ a, A ], symbols[Group2] = [ Cyrillic_ef, Cyrillic_EF ] };
    key <AB03> { repeat = Yes, type = "ALPHABETIC",
      symbols[Group1] = [ c, C ], symbols[Group2] = [ Cyrillic_es, Cyrillic_ES ] };
  };
};
"#;

/// The keys by the codes that the protocol uses.
pub(crate) const KEY_A: u32 = 30;
pub(crate) const KEY_C: u32 = 46;
pub(crate) const KEY_V: u32 = 47;
pub(crate) const KEY_SHIFT: u32 = 42;

/// The modifiers by the numbers that the protocol uses.
pub(crate) const SHIFT: u32 = 1;
pub(crate) const CONTROL: u32 = 4;

pub(crate) struct Devices {
    pub(crate) seats: Vec<WlSeat>,
    pub(crate) pointer: Option<WlPointer>,
    pub(crate) keyboard: Option<WlKeyboard>,
    pub(crate) touch: Option<WlTouch>,
    /// What the window wants the pointer to look like, with the serial that it named.
    pub(crate) cursor: Option<(u32, Option<Shape>)>,
    /// The pointer that the window draws itself, and the pixel of it that points.
    pub(crate) drawn_cursor: Option<(u32, WlSurface, [i32; 2])>,
    pub(crate) keymap: Vec<u8>,
    /// The repetitions in a second, and the delay before in milliseconds.
    pub(crate) rhythm: (i32, i32),
    pub(crate) plugged: Plugged,
    has_any: bool,
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            seats: Vec::new(),
            pointer: None,
            keyboard: None,
            touch: None,
            cursor: None,
            drawn_cursor: None,
            keymap: KEYMAP.into(),
            rhythm: (0, 0),
            plugged: Plugged::default(),
            has_any: true,
        }
    }
}

impl Devices {
    pub(crate) fn capabilities(&self) -> Capability {
        match self.has_any {
            true => Capability::Pointer | Capability::Keyboard | Capability::Touch,
            false => Capability::empty(),
        }
    }

    /// Take the devices away.
    pub(crate) fn unplug(&mut self) {
        self.has_any = false;
        self.tell_capabilities();
    }

    /// Say which devices there are.
    pub(crate) fn tell_capabilities(&self) {
        let all = self.capabilities();
        self.seats.iter().for_each(|seat| seat.capabilities(all));
    }

    fn pointer(&self) -> &WlPointer {
        self.pointer.as_ref().unwrap()
    }

    fn keyboard(&self) -> &WlKeyboard {
        self.keyboard.as_ref().unwrap()
    }
}

impl State {
    pub(super) fn add_pointer(&mut self, pointer: WlPointer) {
        self.devices.pointer = Some(pointer);
    }

    pub(super) fn add_keyboard(&mut self, keyboard: WlKeyboard) {
        self.devices.keyboard = Some(keyboard);
        self.send_keymap();
        let (rate, delay) = self.devices.rhythm;
        self.devices.keyboard().repeat_info(rate, delay);
    }

    pub(crate) fn send_keymap(&self) {
        let keymap = &self.devices.keymap;
        let mut file = File::from(memfd_create("keymap", MemfdFlags::CLOEXEC).unwrap());
        file.write_all(keymap).unwrap();
        file.write_all(&[0]).unwrap();
        let size = u32::try_from(keymap.len() + 1).unwrap();
        let keyboard = self.devices.keyboard();
        keyboard.keymap(KeymapFormat::XkbV1, file.as_fd(), size);
    }

    /// Plug the devices of a user in, as a compositor of an older version has them.
    pub(crate) fn plug_old_seat(&self, version: u32) {
        self.handle.create_global::<Self, WlSeat, _>(version, ());
    }

    /// Give the window the focus, or take it away.
    pub(crate) fn focus(&mut self, is_focused: bool) {
        let serial = self.next_serial();
        let TestSurface { surface, .. } = self.window();
        let surface = surface.clone();
        match is_focused {
            true => self.devices.keyboard().enter(serial, &surface, Vec::new()),
            false => self.devices.keyboard().leave(serial, &surface),
        }
    }

    /// Returns the serial of the change.
    pub(crate) fn key(&mut self, key: u32, state: KeyState) -> u32 {
        let serial = self.next_serial();
        self.devices.keyboard().key(serial, 0, key, state);
        serial
    }

    /// Press a key with Control held down. Returns the serial of the press.
    pub(crate) fn press_shortcut(&mut self, key: u32) -> u32 {
        self.hold(CONTROL, 0);
        let serial = self.key(key, KeyState::Pressed);
        self.key(key, KeyState::Released);
        self.hold(0, 0);
        serial
    }

    pub(crate) fn hold(&mut self, modifiers: u32, layout: u32) {
        let serial = self.next_serial();
        let keyboard = self.devices.keyboard();
        keyboard.modifiers(serial, modifiers, 0, 0, layout);
    }

    /// Let the pointer come into the window. Returns the serial of that.
    pub(crate) fn point(&mut self, left: f64, top: f64) -> u32 {
        let serial = self.next_serial();
        let surface = self.window().surface.clone();
        let pointer = self.devices.pointer();
        pointer.enter(serial, &surface, left, top);
        pointer.frame();
        serial
    }

    pub(crate) fn stop_pointing(&mut self) {
        let serial = self.next_serial();
        let surface = self.window().surface.clone();
        let pointer = self.devices.pointer();
        pointer.leave(serial, &surface);
        pointer.frame();
    }

    /// Put a finger on the window. Returns the serial of that.
    pub(crate) fn touch(&mut self, finger: i32, left: f64, top: f64) -> u32 {
        let serial = self.next_serial();
        let surface = self.window().surface.clone();
        let touch = self.devices.touch.as_ref().unwrap();
        touch.down(serial, 0, &surface, finger, left, top);
        touch.frame();
        serial
    }

    /// Press or release a button by its code. Returns the serial of that.
    pub(crate) fn button(&mut self, button: u32, state: ButtonState) -> u32 {
        let serial = self.next_serial();
        let pointer = self.devices.pointer();
        pointer.button(serial, 0, button, state);
        pointer.frame();
        serial
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlTouch,
        _: wl_touch::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlPointer,
        request: wl_pointer::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_pointer::Request::SetCursor {
            serial,
            surface,
            hotspot_x,
            hotspot_y,
        } = request
        {
            if surface.is_none() {
                state.devices.cursor = Some((serial, None));
            }
            state.devices.drawn_cursor =
                surface.map(|surface| (serial, surface, [hotspot_x, hotspot_y]));
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlKeyboard,
        _: wl_keyboard::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WpCursorShapeManagerV1, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpCursorShapeManagerV1,
        request: wp_cursor_shape_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wp_cursor_shape_manager_v1::Request::GetPointer {
            cursor_shape_device,
            ..
        } = request
        {
            init.init(cursor_shape_device, ());
        }
    }
}

impl Dispatch<WpCursorShapeDeviceV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WpCursorShapeDeviceV1,
        request: wp_cursor_shape_device_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wp_cursor_shape_device_v1::Request::SetShape {
            serial,
            shape: WEnum::Value(shape),
        } = request
        {
            state.devices.cursor = Some((serial, Some(shape)));
        }
    }
}
