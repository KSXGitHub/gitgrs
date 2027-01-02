use super::State;
use crate::{
    keyboard::{KeyState, modifiers},
    window_system::InputEvent,
};
use kbvm::{Components, GroupIndex, Keycode, ModifierMask, lookup::LookupTable};
use keymap::read_keymap;
use repeat::Repeat;
use std::{os::fd::OwnedFd, sync::Arc, time::Instant};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::wl_keyboard::{self, KeymapFormat, WlKeyboard},
};

mod keymap;
mod repeat;

pub(super) struct Keyboard {
    keyboard: WlKeyboard,
    /// `None` until the compositor has sent a keymap that can be read.
    layouts: Option<Arc<LookupTable>>,
    held: Components,
    repeat: Repeat,
    is_focused: bool,
}

impl Keyboard {
    pub(super) fn new(keyboard: WlKeyboard) -> Self {
        Self {
            keyboard,
            layouts: None,
            held: Components::default(),
            repeat: Repeat::default(),
            is_focused: false,
        }
    }

    pub(super) fn release(&self) {
        if self.keyboard.version() >= 3 {
            self.keyboard.release();
        }
    }

    pub(super) fn is_focused(&self) -> bool {
        self.is_focused
    }

    /// When the key that is held down writes again.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.repeat.deadline()
    }

    /// The key that is held down, if it is time for it to write again.
    pub(super) fn repeated(&mut self, now: Instant) -> Option<KeyState> {
        let keycode = self.repeat.due(now)?;
        Some(self.state(keycode))
    }

    fn state(&self, keycode: Keycode) -> KeyState {
        KeyState {
            keycode,
            modifiers: self.held.mods,
            group: self.held.group,
        }
    }

    fn repeats(&self, keycode: Keycode) -> bool {
        let layouts = self.layouts.as_ref();
        layouts.is_some_and(|layouts| layouts.repeats(keycode))
    }

    fn focus_changed(&mut self, is_focused: bool) {
        self.is_focused = is_focused;
        self.repeat.stop();
    }

    fn key_changed(&mut self, key: u32, state: wl_keyboard::KeyState) -> Option<InputEvent> {
        let keycode = Keycode::from_evdev(key);
        match state {
            wl_keyboard::KeyState::Pressed => {
                if self.repeats(keycode) {
                    self.repeat.start(keycode, Instant::now());
                }
                Some(InputEvent::KeyPressed(self.state(keycode)))
            }
            wl_keyboard::KeyState::Released => {
                self.repeat.stop_key(keycode);
                Some(InputEvent::KeyReleased(self.state(keycode)))
            }
            _ => None,
        }
    }

    fn hold(&mut self, [pressed, latched, locked]: [ModifierMask; 3], group: u32) -> InputEvent {
        self.held.mods_pressed = pressed;
        self.held.mods_latched = latched;
        self.held.mods_locked = locked;
        self.held.group_locked = GroupIndex(group);
        self.held.update_effective();
        InputEvent::ModifiersChanged(modifiers(self.held.mods))
    }

    /// Take the layouts. One that makes no sense leaves those before in place.
    fn read_layouts(&mut self, descriptor: OwnedFd, size: u32) -> Option<InputEvent> {
        let layouts = Arc::new(read_keymap(descriptor, size)?);
        self.layouts = Some(Arc::clone(&layouts));
        self.repeat.stop();
        Some(InputEvent::LayoutsChanged(layouts))
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(keyboard) = &mut state.seat.keyboard else {
            return;
        };
        let input = match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => keyboard.read_layouts(fd, size),
            wl_keyboard::Event::Enter { .. } => {
                keyboard.focus_changed(true);
                None
            }
            wl_keyboard::Event::Leave { .. } => {
                keyboard.focus_changed(false);
                None
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(key_state),
                ..
            } => keyboard.key_changed(key, key_state),
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                let held = [mods_depressed, mods_latched, mods_locked].map(ModifierMask);
                Some(keyboard.hold(held, group))
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                keyboard.repeat.set_rhythm(rate, delay);
                None
            }
            _ => None,
        };
        input.into_iter().for_each(|event| state.push_input(event));
        state.update_focus();
    }
}
