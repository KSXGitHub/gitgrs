use super::{
    KeyMeaning, KeyState, Keyboard,
    fixture::{
        ENGLISH, KEY_2, KEY_A, KEY_BACKSPACE, KEY_C, KEY_E, KEY_PLUS, KEY_RETURN, KEY_UNBOUND,
        KEY_X, RUSSIAN, key, layouts,
    },
    modifiers,
};
use egui::{Key, Modifiers};
use kbvm::{GroupIndex, ModifierMask};
use pretty_assertions::assert_eq;
use std::sync::Arc;

fn keyboard() -> Keyboard {
    let mut keyboard = Keyboard::default();
    keyboard.set_layouts(Arc::new(layouts()));
    keyboard
}

fn press_in(group: GroupIndex, code: u8, modifiers: ModifierMask) -> KeyMeaning {
    keyboard().press(KeyState {
        group,
        ..key(code, modifiers)
    })
}

fn press(code: u8, modifiers: ModifierMask) -> KeyMeaning {
    press_in(ENGLISH, code, modifiers)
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
    assert_eq!(
        press(KEY_A, ModifierMask::NONE),
        meaning(Key::A, Some(Key::A), "a"),
    );
    assert_eq!(
        press(KEY_A, ModifierMask::SHIFT),
        meaning(Key::A, Some(Key::A), "A"),
    );
    assert_eq!(
        press(KEY_A, ModifierMask::LOCK),
        meaning(Key::A, Some(Key::A), "A"),
    );
    assert_eq!(press(KEY_E, ModifierMask::MOD5).text, "€");
}

#[test]
fn a_key_writes_in_the_layout_that_is_active_and_keeps_its_latin_name() {
    assert_eq!(
        press_in(RUSSIAN, KEY_C, ModifierMask::NONE),
        meaning(Key::C, Some(Key::C), "с"),
    );
    // The Latin layout decides, rather than the place.
    assert_eq!(
        press_in(RUSSIAN, KEY_X, ModifierMask::NONE),
        meaning(Key::X, Some(Key::B), "и"),
    );
}

#[test]
fn a_shortcut_writes_nothing() {
    for modifier in [
        ModifierMask::CONTROL,
        ModifierMask::ALT,
        ModifierMask::SUPER,
    ] {
        assert_eq!(press(KEY_C, modifier), meaning(Key::C, Some(Key::C), ""));
        let russian = press_in(RUSSIAN, KEY_C, modifier);
        assert_eq!(russian, meaning(Key::C, Some(Key::C), ""));
    }
}

#[test]
fn the_keypad_writes_nothing_with_control() {
    assert_eq!(press(KEY_PLUS, ModifierMask::NONE).text, "+");
    let pressed = press(KEY_PLUS, ModifierMask::CONTROL);
    assert_eq!((pressed.key, pressed.text.as_str()), (Some(Key::Plus), ""));
}

#[test]
fn a_key_without_a_name_in_any_layout_is_named_after_its_place() {
    assert_eq!(
        press(KEY_2, ModifierMask::NONE),
        meaning(Key::Num2, Some(Key::Num2), "é"),
    );
}

/// An on-screen keyboard has its letters in any place.
#[test]
fn a_letter_in_the_place_of_backspace_deletes_nothing() {
    let pressed = press(KEY_BACKSPACE, ModifierMask::NONE);
    assert_eq!((pressed.key, pressed.text.as_str()), (None, "ứ"));
}

#[test]
fn return_writes_no_control_character() {
    assert_eq!(
        press(KEY_RETURN, ModifierMask::NONE),
        meaning(Key::Enter, Some(Key::Enter), ""),
    );
}

#[test]
fn a_key_that_no_layout_binds_keeps_its_place_alone() {
    assert_eq!(
        press(KEY_UNBOUND, ModifierMask::NONE),
        meaning(Key::D, Some(Key::D), ""),
    );
    assert_eq!(press(255, ModifierMask::NONE), KeyMeaning::default());
}

#[test]
fn a_key_that_goes_up_writes_nothing() {
    let released = keyboard().release(key(KEY_A, ModifierMask::NONE));
    assert_eq!(released, meaning(Key::A, Some(Key::A), ""));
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
