use super::{
    KeyMeaning, KeyState, Keyboard,
    fixture::{
        KEY_2, KEY_A, KEY_C, KEY_E, KEY_PLUS, KEY_RETURN, KEY_UNBOUND, KEY_X, RUSSIAN, layouts,
    },
    modifiers,
};
use egui::{Key, Modifiers};
use kbvm::ModifierMask;
use pretty_assertions::assert_eq;
use x11rb::protocol::xproto::KeyButMask;

fn keyboard() -> Keyboard {
    Keyboard::new(layouts())
}

fn press(key: u8, state: impl Into<u16>) -> KeyMeaning {
    keyboard().press(KeyState::new(key, state.into().into()))
}

fn meaning(key: Key, physical_key: Option<Key>, text: &str) -> KeyMeaning {
    KeyMeaning {
        key: Some(key),
        physical_key,
        text: text.to_owned(),
    }
}

#[test]
fn a_key_writes_the_character_of_its_level() {
    assert_eq!(press(KEY_A, 0_u16), meaning(Key::A, Some(Key::A), "a"));
    assert_eq!(
        press(KEY_A, KeyButMask::SHIFT),
        meaning(Key::A, Some(Key::A), "A"),
    );
    assert_eq!(
        press(KEY_A, KeyButMask::LOCK),
        meaning(Key::A, Some(Key::A), "A"),
    );
    assert_eq!(press(KEY_E, KeyButMask::MOD5).text, "€");
}

#[test]
fn a_key_writes_in_the_layout_that_is_active_and_keeps_its_latin_name() {
    assert_eq!(press(KEY_C, RUSSIAN), meaning(Key::C, Some(Key::C), "с"));
    // The Latin layout decides, rather than the place.
    assert_eq!(press(KEY_X, RUSSIAN), meaning(Key::X, Some(Key::B), "и"));
}

#[test]
fn a_shortcut_writes_nothing() {
    for modifier in [KeyButMask::CONTROL, KeyButMask::MOD1, KeyButMask::MOD4] {
        assert_eq!(press(KEY_C, modifier), meaning(Key::C, Some(Key::C), ""));
        let russian = RUSSIAN | u16::from(modifier);
        assert_eq!(press(KEY_C, russian), meaning(Key::C, Some(Key::C), ""));
    }
}

#[test]
fn the_keypad_writes_nothing_with_control() {
    assert_eq!(press(KEY_PLUS, 0_u16).text, "+");
    let pressed = press(KEY_PLUS, KeyButMask::CONTROL);
    assert_eq!((pressed.key, pressed.text.as_str()), (Some(Key::Plus), ""));
}

#[test]
fn a_key_without_a_name_in_any_layout_is_named_after_its_place() {
    assert_eq!(
        press(KEY_2, 0_u16),
        meaning(Key::Num2, Some(Key::Num2), "é"),
    );
}

#[test]
fn return_writes_no_control_character() {
    assert_eq!(
        press(KEY_RETURN, 0_u16),
        meaning(Key::Enter, Some(Key::Enter), ""),
    );
}

#[test]
fn a_key_that_no_layout_binds_keeps_its_place_alone() {
    assert_eq!(press(KEY_UNBOUND, 0_u16), meaning(Key::D, Some(Key::D), ""));
    assert_eq!(press(255, 0_u16), KeyMeaning::default());
}

#[test]
fn a_key_that_goes_up_writes_nothing() {
    let released = keyboard().release(KeyState::new(KEY_A, KeyButMask::default()));
    assert_eq!(released, meaning(Key::A, Some(Key::A), ""));
}

#[test]
fn the_buttons_of_the_mouse_are_no_modifiers() {
    let state = KeyState::new(KEY_A, KeyButMask::BUTTON1 | KeyButMask::SHIFT);
    assert_eq!(state.modifiers(), Modifiers::SHIFT);
}

#[test]
fn control_is_the_command_key() {
    assert_eq!(
        modifiers(ModifierMask::CONTROL),
        Modifiers::CTRL | Modifiers::COMMAND,
    );
    assert_eq!(modifiers(ModifierMask::ALT), Modifiers::ALT);
    assert_eq!(modifiers(ModifierMask::MOD5), Modifiers::NONE);
}
