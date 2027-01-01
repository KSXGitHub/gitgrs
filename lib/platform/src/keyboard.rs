#[cfg(test)]
pub(crate) mod fixture;

pub(crate) use compose::load_in_background as load_compose_file_in_background;

use compose::{Composed, Composer};
use egui::{Key, Modifiers};
use kbvm::{GroupIndex, Keycode, Keysym, ModifierMask, lookup::LookupTable};
use keys::{logical_key, physical_key};
use x11rb::protocol::xproto::KeyButMask;

mod compose;
mod keys;

#[cfg(test)]
mod tests;

/// How many layouts a user can switch between.
const GROUPS: u32 = 4;

/// A key and the state of the keyboard when it went down or up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyState {
    keycode: Keycode,
    modifiers: ModifierMask,
    group: GroupIndex,
}

impl KeyState {
    /// Read a core event, whose state holds the modifiers in its low byte and, since
    /// the XKB extension is in use, the layout in bits 13 and 14.
    pub(crate) fn new(detail: u8, state: KeyButMask) -> Self {
        let state = u32::from(u16::from(state));
        Self {
            keycode: Keycode::from_x11(detail.into()),
            modifiers: ModifierMask(state & 0xff),
            group: GroupIndex((state >> 13) & 3),
        }
    }

    pub(crate) fn modifiers(self) -> Modifiers {
        modifiers(self.modifiers)
    }
}

pub(crate) fn modifiers(mask: ModifierMask) -> Modifiers {
    let is_held = |modifier| mask.contains(modifier);
    Modifiers {
        alt: is_held(ModifierMask::ALT),
        ctrl: is_held(ModifierMask::CONTROL),
        shift: is_held(ModifierMask::SHIFT),
        mac_cmd: false,
        command: is_held(ModifierMask::CONTROL),
    }
}

/// What a key means in the layout that is active.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct KeyMeaning {
    pub(crate) key: Option<Key>,
    pub(crate) physical_key: Option<Key>,
    /// What the key writes. Empty for a key that is a command or only goes up.
    pub(crate) text: String,
}

pub(crate) struct Keyboard {
    layouts: LookupTable,
    composer: Composer,
}

impl Keyboard {
    pub(crate) fn new(layouts: LookupTable) -> Self {
        Self {
            layouts,
            composer: Composer::default(),
        }
    }

    pub(crate) fn set_layouts(&mut self, layouts: LookupTable) {
        self.layouts = layouts;
        self.forget_sequence();
    }

    /// Give up a sequence of dead keys, as when the window loses the focus.
    pub(crate) fn forget_sequence(&mut self) {
        self.composer.reset();
    }

    pub(crate) fn press(&mut self, state: KeyState) -> KeyMeaning {
        KeyMeaning {
            text: self.write(state),
            ..self.release(state)
        }
    }

    pub(crate) fn release(&self, state: KeyState) -> KeyMeaning {
        let physical_key = physical_key(state.keycode);
        KeyMeaning {
            key: self
                .key(state)
                .or_else(|| self.key_of_another_layout(state))
                .or(physical_key),
            physical_key,
            text: String::new(),
        }
    }

    fn key(&self, state: KeyState) -> Option<Key> {
        self.keysyms(state).find_map(logical_key)
    }

    /// A shortcut such as Ctrl+C has to work in a layout without Latin letters.
    fn key_of_another_layout(&self, state: KeyState) -> Option<Key> {
        (0..GROUPS)
            .map(|group| KeyState {
                group: GroupIndex(group),
                ..state
            })
            .find_map(|state| self.key(state))
    }

    fn keysyms(&self, state: KeyState) -> impl Iterator<Item = Keysym> {
        self.layouts
            .lookup(state.group, state.modifiers, state.keycode)
            .with_ctrl_transform(false)
            .with_ctrl_fallback(false)
            .into_iter()
            .map(|properties| properties.keysym())
    }

    fn write(&mut self, state: KeyState) -> String {
        // The keys of the keypad take Ctrl as a part of their level, though they write the same.
        if state.modifiers.contains(ModifierMask::CONTROL) {
            return String::new();
        }
        let held = self
            .layouts
            .lookup(state.group, state.modifiers, state.keycode)
            .remaining_mods();
        let commands = ModifierMask::CONTROL | ModifierMask::ALT | ModifierMask::SUPER;
        if held & commands != ModifierMask::NONE {
            return String::new();
        }
        let keysyms: Vec<_> = self.keysyms(state).collect();
        keysyms
            .into_iter()
            .map(|keysym| match self.composer.feed(keysym) {
                Composed::Unchanged => keysym.char().map(String::from).unwrap_or_default(),
                Composed::Swallowed => String::new(),
                Composed::Text(text) => text,
            })
            .filter(|text| !text.chars().any(char::is_control))
            .collect()
    }
}
