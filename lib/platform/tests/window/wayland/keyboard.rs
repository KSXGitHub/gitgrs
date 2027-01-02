use super::{
    compositor::{
        Compositor,
        seat::{CONTROL, KEY_A, KEY_C, KEY_SHIFT, SHIFT},
    },
    open, start,
};
use crate::probe::TestWindow;
use egui::{Event, Key, Modifiers};
use pretty_assertions::assert_eq;
use std::time::Duration;
use wayland_server::{
    Resource,
    protocol::{wl_keyboard::KeyState, wl_pointer::Axis, wl_seat::Capability},
};

const RUSSIAN: u32 = 1;

fn type_key(compositor: &Compositor, key: u32) {
    compositor.act(|state| {
        state.key(key, KeyState::Pressed);
        state.key(key, KeyState::Released);
    });
}

fn hold(compositor: &Compositor, modifiers: u32, layout: u32) {
    compositor.act(|state| state.hold(modifiers, layout));
}

#[test]
fn a_key_writes_in_the_layout_and_the_level_that_are_active() {
    let compositor = start();
    let window = open(&compositor);
    type_key(&compositor, KEY_A);
    hold(&compositor, SHIFT, 0);
    type_key(&compositor, KEY_A);
    hold(&compositor, 0, RUSSIAN);
    type_key(&compositor, KEY_A);
    window.wait_for("the letters", |report| report.text == "aAф");
    window.close();
}

#[test]
fn a_shortcut_works_in_a_layout_without_latin_letters() {
    let compositor = start();
    let window = open(&compositor);
    hold(&compositor, CONTROL, RUSSIAN);
    type_key(&compositor, KEY_C);
    window.events_until("the copy", |event| *event == Event::Copy);
    window.close();
}

/// Open a window whose compositor asks for repetitions, and hold a key down.
fn open_and_hold(rhythm: (i32, i32), key: u32) -> (Compositor, TestWindow) {
    let compositor = start();
    compositor.act(|state| state.devices.rhythm = rhythm);
    let window = open(&compositor);
    compositor.act(|state| state.key(key, KeyState::Pressed));
    (compositor, window)
}

/// Whether a key writes or goes down in a while. The cursor of the field blinks meanwhile.
fn is_repeating(window: &TestWindow) -> bool {
    let is_key = |event: &Event| matches!(event, Event::Text(_) | Event::Key { pressed: true, .. });
    let mut events = Vec::new();
    for _ in 0..2 {
        events.clear();
        std::thread::sleep(Duration::from_millis(200));
        window.take_reports(|report| events.extend(report.events));
    }
    events.iter().any(is_key)
}

#[test]
fn a_key_that_is_held_down_repeats_until_it_goes_up() {
    let (compositor, window) = open_and_hold((50, 100), KEY_A);
    window.wait_for("repetitions", |report| report.text.len() > 5);
    // Another key that goes up is no reason to stop.
    compositor.act(|state| state.key(KEY_C, KeyState::Released));
    let length = window.wait_for("a frame", |_| true).text.len();
    window.wait_for("more", |report| report.text.len() > length + 5);
    compositor.act(|state| state.key(KEY_A, KeyState::Released));
    assert!(!is_repeating(&window));
    window.close();
}

#[test]
fn a_repetition_follows_the_modifiers() {
    let (compositor, window) = open_and_hold((50, 100), KEY_A);
    window.wait_for("repetitions", |report| report.text.len() > 2);
    compositor.act(|state| state.key(KEY_SHIFT, KeyState::Pressed));
    hold(&compositor, SHIFT, 0);
    window.wait_for("capitals", |report| report.text.ends_with("AAA"));
    window.close();
}

#[test]
fn a_key_stops_repeating_with_the_focus() {
    let (compositor, window) = open_and_hold((50, 100), KEY_A);
    window.wait_for("repetitions", |report| report.text.len() > 2);
    compositor.act(|state| state.focus(false));
    window.wait_for("no focus", |report| !report.state.is_focused);
    assert!(!is_repeating(&window));
    window.close();
}

/// Turn the wheel, and look at the modifiers that count for it.
fn modifiers_of_wheel(compositor: &Compositor, window: &TestWindow) -> Modifiers {
    compositor.act(|state| {
        let pointer = state.devices.pointer.as_ref().unwrap();
        pointer.axis(0, Axis::VerticalScroll, 15.0);
        pointer.frame();
    });
    let is_wheel = |event: &Event| matches!(event, Event::MouseWheel { .. });
    match window.events_until("the wheel", is_wheel).pop() {
        Some(Event::MouseWheel { modifiers, .. }) => modifiers,
        event => panic!("{event:?}"),
    }
}

/// The compositor does not say when a key goes up in another window.
#[test]
fn modifiers_are_held_no_longer_than_the_focus() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        state.hold(CONTROL, 0);
    });
    let control = Modifiers::CTRL | Modifiers::COMMAND;
    assert_eq!(modifiers_of_wheel(&compositor, &window), control);
    compositor.act(|state| state.focus(false));
    assert_eq!(modifiers_of_wheel(&compositor, &window), Modifiers::NONE);
    compositor.act(|state| {
        state.focus(true);
        state.hold(CONTROL, 0);
    });
    assert_eq!(modifiers_of_wheel(&compositor, &window), control);
    // The keyboard is pulled out.
    compositor.act(|state| {
        let seats = state.devices.seats.iter();
        seats.for_each(|seat| seat.capabilities(Capability::Pointer));
    });
    assert_eq!(modifiers_of_wheel(&compositor, &window), Modifiers::NONE);
    window.close();
}

#[test]
fn a_key_repeats_only_if_the_user_and_the_layout_want_it() {
    for (rhythm, key) in [((0, 100), KEY_A), ((50, 100), KEY_SHIFT)] {
        let (_compositor, window) = open_and_hold(rhythm, key);
        window.events_until("the key", |event| {
            matches!(
                event,
                Event::Key {
                    key: Key::A | Key::ShiftLeft,
                    ..
                },
            )
        });
        // No desktop repeats a key after a shorter time by itself.
        std::thread::sleep(Duration::from_millis(600));
        assert!(!is_repeating(&window));
        window.close();
    }
}

/// The cursor of a field blinks, and wakes the window now and then.
#[test]
fn a_key_repeats_in_a_window_where_nothing_else_happens() {
    let compositor = start();
    compositor.act(|state| state.devices.rhythm = (20, 100));
    let window = open(&compositor);
    window.without_field();
    compositor.act(|state| state.key(KEY_A, KeyState::Pressed));
    for number in 1..=5 {
        window.events_until(&format!("letter {number}"), |event| {
            matches!(event, Event::Text(_))
        });
    }
    compositor.act(|state| state.key(KEY_A, KeyState::Released));
    window.close();
}

/// A key that went up while the app was busy has not been held down.
#[test]
fn a_busy_app_does_not_repeat_a_key_that_went_up() {
    let compositor = start();
    compositor.act(|state| state.devices.rhythm = (50, 100));
    let window = open(&compositor);
    window.order(|_, _| std::thread::sleep(Duration::from_millis(400)));
    std::thread::sleep(Duration::from_millis(50));
    type_key(&compositor, KEY_A);
    window.wait_for("the letter", |report| report.text == "a");
    window.settle();
    window.order(|_, _| {});
    assert_eq!(window.wait_for("a frame", |_| true).text, "a");
    window.close();
}

/// Without a keymap, a key keeps its place.
#[test]
fn a_keymap_that_makes_no_sense_is_ignored() {
    for keymap in [
        &b""[..],
        b"xkb_keymap {",
        b"\xff\xfe\0\0",
        b"xkb_keymap { };",
    ] {
        let compositor = start();
        compositor.act(|state| state.devices.keymap = keymap.to_vec());
        let window = open(&compositor);
        type_key(&compositor, KEY_A);
        window.events_until("the key", |event| {
            matches!(event, Event::Key { key: Key::A, .. })
        });
        window.close();
    }
}

#[test]
fn a_later_keymap_that_makes_no_sense_leaves_the_layouts() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.devices.keymap = b"nonsense".to_vec();
        state.send_keymap();
    });
    type_key(&compositor, KEY_A);
    window.wait_for("the letter", |report| report.text == "a");
    window.close();
}

/// The compositor says that the key has gone up only once it goes on.
#[test]
fn a_key_does_not_repeat_while_the_compositor_stands_still() {
    let (compositor, window) = open_and_hold((50, 100), KEY_A);
    let repeated = window.wait_for("repetitions", |report| report.text.len() > 2);
    compositor.act(|state| {
        std::thread::sleep(Duration::from_millis(600));
        state.key(KEY_A, KeyState::Released);
    });
    assert!(!is_repeating(&window));
    window.order(|_, _| {});
    let text = window.wait_for("a frame", |_| true).text;
    // A few were under way, and not the 30 of this time.
    assert!(text.len() < repeated.text.len() + 10, "{text}");
    window.close();
}

/// A compositor would go on to tell it of every key, and each letter would come twice once
/// the keyboard is back.
#[test]
fn a_keyboard_that_is_pulled_out_is_given_back() {
    let compositor = start();
    let window = open(&compositor);
    let give = |capabilities| {
        compositor.act(|state| {
            let seats = state.devices.seats.iter();
            seats.for_each(|seat| seat.capabilities(capabilities));
        });
    };
    let before = compositor.act(|state| state.devices.keyboard.clone().unwrap());
    give(Capability::Pointer);
    compositor.wait_for("end of the keyboard", |_| {
        (!before.is_alive()).then_some(())
    });
    give(Capability::Pointer | Capability::Keyboard);
    compositor.wait_for("another keyboard", |state| {
        let keyboard = state.devices.keyboard.as_ref();
        keyboard.filter(|keyboard| **keyboard != before).map(drop)
    });
    compositor.act(|state| state.focus(true));
    type_key(&compositor, KEY_A);
    window.wait_for("the letter", |report| report.text == "a");
    window.close();
}
