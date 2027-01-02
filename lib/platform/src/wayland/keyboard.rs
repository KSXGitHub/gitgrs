use super::{State, serial::Serial};
use crate::{
    keyboard::{KeyState, modifiers},
    window_system::InputEvent,
};
use egui::Modifiers;
use kbvm::{Components, GroupIndex, Keycode, ModifierMask, lookup::LookupTable};
use keymap::read_keymap;
use repeat::Repeat;
use std::{os::fd::OwnedFd, sync::Arc, time::Instant};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{
        wl_callback::WlCallback,
        wl_keyboard::{self, KeymapFormat, WlKeyboard},
    },
};

mod keymap;
mod repeat;

pub(super) struct Keyboard {
    keyboard: WlKeyboard,
    /// `None` until the compositor has sent a keymap that can be read.
    layouts: Option<Arc<LookupTable>>,
    held: Components,
    repeat: Repeat,
    /// Is alive until the compositor has seen that a repetition is due.
    question: Option<WlCallback>,
    is_focused: bool,
}

impl Keyboard {
    pub(super) fn new(keyboard: WlKeyboard) -> Self {
        Self {
            keyboard,
            layouts: None,
            held: Components::default(),
            repeat: Repeat::default(),
            question: None,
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

    /// When the next repetition is due. `None` while the compositor has not answered.
    pub(super) fn deadline(&self) -> Option<Instant> {
        match self.question {
            Some(_) => None,
            None => self.repeat.deadline(),
        }
    }

    /// The key that is held down, if it is time for it to write again.
    ///
    /// A compositor that stands still cannot say that the key has gone up. So each repetition
    /// waits for an answer, before which the compositor tells everything that came earlier.
    pub(super) fn repeated(
        &mut self,
        now: Instant,
        ask: impl FnOnce() -> WlCallback,
    ) -> Option<KeyState> {
        if let Some(question) = &self.question {
            if question.is_alive() {
                return None;
            }
            self.question = None;
            let keycode = self.repeat.due(now)?;
            return Some(self.state(keycode));
        }
        if self.repeat.deadline().is_some_and(|due| now >= due) {
            self.question = Some(ask());
        }
        None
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

    fn entered(&mut self) {
        self.is_focused = true;
        self.repeat.stop();
    }

    /// The window has the focus no more. What happens to the keys from now on is not told.
    pub(super) fn left(&mut self) -> InputEvent {
        self.is_focused = false;
        self.repeat.stop();
        self.held = Components::default();
        InputEvent::ModifiersChanged(Modifiers::NONE)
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

impl Keyboard {
    /// Take an event that is about no key. Returns what it means to the event loop.
    fn take(&mut self, event: wl_keyboard::Event) -> Option<InputEvent> {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => return self.read_layouts(fd, size),
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                let held = [mods_depressed, mods_latched, mods_locked].map(ModifierMask);
                return Some(self.hold(held, group));
            }
            wl_keyboard::Event::Enter { .. } => self.entered(),
            wl_keyboard::Event::Leave { .. } => return Some(self.left()),
            wl_keyboard::Event::RepeatInfo { rate, delay } => self.repeat.set_rhythm(rate, delay),
            _ => {}
        }
        None
    }
}

impl State {
    fn key_changed(&mut self, serial: Serial, key: u32, key_state: wl_keyboard::KeyState) {
        if key_state == wl_keyboard::KeyState::Pressed {
            self.seat.note_key(serial);
            if let Some(text_input) = &mut self.seat.text_input {
                text_input.key_pressed();
            }
        }
        let keyboard = self.seat.keyboard.as_mut();
        let input = keyboard.and_then(|keyboard| keyboard.key_changed(key, key_state));
        input.into_iter().for_each(|event| self.push_input(event));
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
        if let wl_keyboard::Event::Key {
            serial,
            key,
            state: WEnum::Value(key_state),
            ..
        } = event
        {
            return state.key_changed(Serial(serial), key, key_state);
        }
        let keyboard = state.seat.keyboard.as_mut();
        let input = keyboard.and_then(|keyboard| keyboard.take(event));
        input.into_iter().for_each(|event| state.push_input(event));
        state.update_focus();
    }
}
