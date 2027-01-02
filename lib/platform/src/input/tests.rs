use super::Input;
use crate::{
    clipboard::{Paste, Pasted},
    keyboard::fixture::{KEY_A, KEY_C, KEY_DELETE, KEY_V, KEY_X, key, layouts},
    scale::Scale,
    window_system::{InputEvent, ScrollDelta},
};
use egui::{
    Event, ImeEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, TouchPhase,
    Vec2, pos2, vec2,
};
use kbvm::ModifierMask;
use pretty_assertions::assert_eq;
use std::sync::Arc;

const COMMAND: Modifiers = Modifiers {
    command: true,
    ..Modifiers::CTRL
};

fn input() -> Input {
    let mut input = Input::new(Scale::new(2.0).unwrap());
    input.handle(InputEvent::LayoutsChanged(Arc::new(layouts())));
    input
}

fn press(code: u8, modifiers: ModifierMask) -> InputEvent {
    InputEvent::KeyPressed(key(code, modifiers))
}

fn moved(pixel: (i16, i16)) -> InputEvent {
    InputEvent::PointerMoved(pixel.into())
}

fn wheel(unit: MouseWheelUnit, delta: Vec2) -> Event {
    Event::MouseWheel {
        unit,
        delta,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    }
}

fn click(position: (f32, f32), button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: position.into(),
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_key_writes_its_text_after_it_went_down() {
    let mut input = input();
    assert_eq!(input.handle(press(KEY_A, ModifierMask::SHIFT)), None);
    input.handle(InputEvent::KeyReleased(key(KEY_A, ModifierMask::NONE)));
    let key = |pressed, modifiers| Event::Key {
        key: Key::A,
        physical_key: Some(Key::A),
        pressed,
        repeat: false,
        modifiers,
    };
    assert_eq!(
        input.take_events(),
        [
            key(true, Modifiers::SHIFT),
            Event::Text("A".to_owned()),
            key(false, Modifiers::NONE),
        ],
    );
    assert!(!input.has_events());
}

#[test]
fn the_shortcuts_of_the_clipboard_are_events_of_their_own() {
    let mut input = input();
    for (code, modifiers, expected) in [
        (KEY_C, ModifierMask::CONTROL, Event::Copy),
        (KEY_X, ModifierMask::CONTROL, Event::Cut),
        (KEY_DELETE, ModifierMask::SHIFT, Event::Cut),
    ] {
        assert_eq!(input.handle(press(code, modifiers)), None);
        assert_eq!(input.take_events(), [expected]);
        assert_eq!(input.handle(press(code, ModifierMask::NONE)), None);
        let events = input.take_events();
        assert!(matches!(events.first(), Some(Event::Key { .. })), "{code}");
    }
}

/// The clipboard holds something else until a frame has carried out the copy.
#[test]
fn a_paste_right_after_a_copy_waits_for_the_frame() {
    let mut input = input();
    input.handle(press(KEY_C, ModifierMask::CONTROL));
    let paste = || press(KEY_V, ModifierMask::CONTROL);
    assert_eq!(input.handle(paste()), None);
    assert_eq!(input.take_events(), [Event::Copy]);
    assert_eq!(input.take_postponed(), [Paste::Clipboard]);
    assert_eq!(input.handle(paste()), Some(Paste::Clipboard));
    assert_eq!(input.take_postponed(), []);
}

/// A paste waits for the program that owns the text.
#[test]
fn a_paste_is_asked_for_and_arrives_later() {
    use super::{EditingCommand, editing_command};
    let is_paste =
        |key, modifiers| matches!(editing_command(key, modifiers), Some(EditingCommand::Paste));
    assert!(is_paste(Key::V, COMMAND));
    assert!(is_paste(Key::Insert, Modifiers::SHIFT));
    assert!(is_paste(Key::Paste, Modifiers::NONE));
    assert!(!is_paste(Key::V, Modifiers::NONE));
    assert!(!is_paste(Key::Insert, Modifiers::NONE));
    assert!(!is_paste(Key::V, COMMAND | Modifiers::ALT));

    let mut input = input();
    let position = pos2(3.0, 4.0);
    for (paste, text) in [
        (Paste::Clipboard, "one\r\ntwo"),
        (Paste::PrimarySelection(position), "three"),
        (Paste::Clipboard, ""),
    ] {
        let text = text.to_owned();
        input.handle(InputEvent::Pasted(Pasted { paste, text }));
    }
    assert_eq!(
        input.take_events(),
        [
            Event::Paste("one\ntwo".to_owned()),
            Event::MiddleClickPaste {
                pos: position,
                text: "three".to_owned(),
            },
        ],
    );
}

#[test]
fn positions_are_in_points() {
    let mut input = input();
    input.handle(moved((20, 41)));
    input.handle(moved((20, 41)));
    assert_eq!(input.take_events(), [Event::PointerMoved(pos2(10.0, 20.5))]);
}

#[test]
fn a_click_tells_where_it_is() {
    let mut input = input();
    input.handle(moved((20, 40)));
    let button = PointerButton::Secondary;
    assert_eq!(input.handle(InputEvent::ButtonPressed(button)), None);
    input.handle(moved((22, 40)));
    input.handle(InputEvent::ButtonReleased(button));
    assert_eq!(
        input.take_events(),
        [
            Event::PointerMoved(pos2(10.0, 20.0)),
            click((10.0, 20.0), button, true),
            Event::PointerMoved(pos2(11.0, 20.0)),
            click((11.0, 20.0), button, false),
        ],
    );
}

#[test]
fn the_middle_button_asks_for_the_selected_text() {
    let mut input = input();
    input.handle(moved((20, 40)));
    let paste = input.handle(InputEvent::ButtonPressed(PointerButton::Middle));
    assert_eq!(paste, Some(Paste::PrimarySelection(pos2(10.0, 20.0))));
}

#[test]
fn a_drag_goes_on_outside_the_window() {
    let mut input = input();
    input.handle(moved((2, 2)));
    input.handle(InputEvent::ButtonPressed(PointerButton::Primary));
    input.take_events();
    input.handle(InputEvent::PointerLeft);
    assert_eq!(input.take_events(), []);
    input.handle(InputEvent::ButtonReleased(PointerButton::Primary));
    input.handle(InputEvent::PointerLeft);
    assert_eq!(
        input.take_events(),
        [
            click((1.0, 1.0), PointerButton::Primary, false),
            Event::PointerGone,
        ],
    );
}

#[test]
fn a_button_that_the_window_manager_took_over_goes_up() {
    let mut input = input();
    input.handle(moved((2, 2)));
    input.handle(InputEvent::ButtonPressed(PointerButton::Primary));
    input.take_events();
    input.pointer_taken();
    input.pointer_taken();
    let released = click((1.0, 1.0), PointerButton::Primary, false);
    assert_eq!(input.take_events(), [released]);
}

#[test]
fn a_press_that_was_taken_is_no_click_and_drags_nothing() {
    let mut input = input();
    input.handle(moved((2, 2)));
    input.handle(InputEvent::ButtonPressed(PointerButton::Primary));
    input.take_events();
    input.handle(InputEvent::ButtonTaken(PointerButton::Primary));
    input.handle(InputEvent::PointerLeft);
    let events = input.take_events();
    let [
        Event::PointerMoved(away),
        Event::PointerMoved(back),
        release,
        Event::PointerGone,
    ] = events.as_slice()
    else {
        panic!("{events:?}");
    };
    assert!(away.distance(pos2(1.0, 1.0)) > 1000.0);
    assert_eq!(*back, pos2(1.0, 1.0));
    assert_eq!(*release, click((1.0, 1.0), PointerButton::Primary, false));
}

#[test]
fn a_wheel_scrolls_by_lines_and_a_touchpad_by_points() {
    let mut input = input();
    let down = vec2(0.0, -1.0);
    input.handle(InputEvent::Scrolled(ScrollDelta::Steps(down)));
    input.handle(InputEvent::Scrolled(ScrollDelta::Points(down)));
    assert_eq!(
        input.take_events(),
        [
            wheel(MouseWheelUnit::Line, down),
            wheel(MouseWheelUnit::Point, down),
        ],
    );
}

#[test]
fn what_an_input_method_composes_is_passed_on() {
    let mut input = input();
    let commit = ImeEvent::Commit("é".to_owned());
    input.handle(InputEvent::Composed(commit.clone()));
    assert_eq!(input.take_events(), [Event::Ime(commit)]);
}

/// egui forgets the modifiers when the window loses the focus.
#[test]
fn held_modifiers_are_told_again_with_the_focus() {
    let mut input = input();
    for _ in 0..2 {
        input.handle(InputEvent::ModifiersChanged(COMMAND));
    }
    assert_eq!(input.take_events(), [Event::ModifiersChanged(COMMAND)]);
    input.focus_changed(false);
    input.focus_changed(true);
    assert_eq!(
        input.take_events(),
        [
            Event::WindowFocused(false),
            Event::WindowFocused(true),
            Event::ModifiersChanged(COMMAND),
        ],
    );
}
