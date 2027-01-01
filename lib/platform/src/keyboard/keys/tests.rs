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
        (syms::Clear, Key::Clear),
        (syms::KP_Begin, Key::Clear),
        (syms::Menu, Key::Menu),
        (syms::Help, Key::Help),
        (syms::Pause, Key::Pause),
        (syms::Break, Key::Pause),
        (syms::Print, Key::PrintScreen),
        (syms::F1, Key::F1),
        (syms::F12, Key::F12),
        (syms::F35, Key::F35),
    ]);
}

/// Without Num Lock, the keypad does what the keys beside it do.
#[test]
fn keys_that_move_the_cursor_are_there_twice() {
    for (keysym, on_keypad, key) in [
        (syms::Left, syms::KP_Left, Key::ArrowLeft),
        (syms::Right, syms::KP_Right, Key::ArrowRight),
        (syms::Up, syms::KP_Up, Key::ArrowUp),
        (syms::Down, syms::KP_Down, Key::ArrowDown),
        (syms::Home, syms::KP_Home, Key::Home),
        (syms::End, syms::KP_End, Key::End),
        (syms::Page_Up, syms::KP_Page_Up, Key::PageUp),
        (syms::Page_Down, syms::KP_Page_Down, Key::PageDown),
        (syms::Insert, syms::KP_Insert, Key::Insert),
        (syms::Delete, syms::KP_Delete, Key::Delete),
    ] {
        all([(keysym, key), (on_keypad, key)]);
    }
}

#[test]
fn a_modifier_has_a_side() {
    all([
        (syms::Shift_L, Key::ShiftLeft),
        (syms::Shift_R, Key::ShiftRight),
        (syms::Control_L, Key::ControlLeft),
        (syms::Control_R, Key::ControlRight),
        (syms::Alt_L, Key::AltLeft),
        (syms::Alt_R, Key::AltRight),
        (syms::ISO_Level3_Shift, Key::AltRight),
        (syms::Super_L, Key::SuperLeft),
        (syms::Super_R, Key::SuperRight),
        (syms::Caps_Lock, Key::CapsLock),
        (syms::Num_Lock, Key::NumLock),
        (syms::Scroll_Lock, Key::ScrollLock),
    ]);
}

#[test]
fn keys_of_a_multimedia_keyboard_are_named() {
    all([
        (syms::XF86Copy, Key::Copy),
        (syms::XF86Cut, Key::Cut),
        (syms::XF86Paste, Key::Paste),
        (syms::XF86Back, Key::BrowserBack),
        (syms::XF86Forward, Key::BrowserForward),
        (syms::XF86Refresh, Key::BrowserRefresh),
        (syms::XF86Reload, Key::BrowserRefresh),
        (syms::XF86Search, Key::BrowserSearch),
        (syms::XF86HomePage, Key::BrowserHome),
        (syms::XF86Favorites, Key::BrowserFavorites),
        (syms::XF86Stop, Key::BrowserStop),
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
