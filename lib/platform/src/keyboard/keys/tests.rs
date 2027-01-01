use super::{logical_key, physical_key};
use egui::Key;
use kbvm::{Keycode, Keysym, evdev, syms};
use pretty_assertions::assert_eq;

fn all<const COUNT: usize>(pairs: [(Keysym, Key); COUNT]) {
    for (keysym, key) in pairs {
        assert_eq!(logical_key(keysym), Some(key), "{keysym:?}");
    }
}

#[test]
fn characters_stand_for_their_keys_whatever_their_case() {
    all([
        (syms::a, Key::A),
        (syms::A, Key::A),
        (syms::_1, Key::Num1),
        (syms::slash, Key::Slash),
        (syms::question, Key::Questionmark),
        (syms::space, Key::Space),
        (syms::KP_7, Key::Num7),
        (syms::KP_Add, Key::Plus),
    ]);
}

#[test]
fn keys_without_a_character_are_named() {
    all([
        (syms::Return, Key::Enter),
        (syms::KP_Enter, Key::Enter),
        (syms::ISO_Left_Tab, Key::Tab),
        (syms::BackSpace, Key::Backspace),
        (syms::Escape, Key::Escape),
        (syms::KP_Delete, Key::Delete),
        (syms::Page_Up, Key::PageUp),
        (syms::F1, Key::F1),
        (syms::F12, Key::F12),
        (syms::F35, Key::F35),
        (syms::Shift_R, Key::ShiftRight),
        (syms::XF86Back, Key::BrowserBack),
    ]);
}

#[test]
fn a_letter_outside_the_latin_alphabet_stands_for_no_key() {
    for keysym in [
        syms::Cyrillic_es,
        syms::eacute,
        syms::dead_acute,
        syms::NoSymbol,
    ] {
        assert_eq!(logical_key(keysym), None, "{keysym:?}");
    }
}

#[test]
fn a_physical_key_is_the_one_of_an_american_keyboard() {
    for (code, key) in [
        (evdev::_1, Key::Num1),
        (evdev::Q, Key::Q),
        (evdev::A, Key::A),
        (evdev::GRAVE, Key::Backtick),
        (evdev::Z, Key::Z),
        (evdev::C, Key::C),
        (evdev::SLASH, Key::Slash),
    ] {
        assert_eq!(physical_key(code), Some(key), "{code:?}");
    }
}

#[test]
fn a_key_outside_the_typing_block_has_no_physical_key() {
    for code in [
        evdev::ESC,
        evdev::RIGHTSHIFT,
        evdev::F1,
        Keycode::from_evdev(0),
        Keycode::from_evdev(u32::MAX - 8),
    ] {
        assert_eq!(physical_key(code), None, "{code:?}");
    }
}
