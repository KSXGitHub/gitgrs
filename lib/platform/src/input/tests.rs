use super::{Input, Paste};
use crate::{
    keyboard::fixture::{KEY_A, KEY_C, KEY_DELETE, KEY_V, KEY_X, layouts},
    scale::Scale,
    scroll::{Direction, ScrollAxis, SmoothScroll},
};
use egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, TouchPhase, Vec2, pos2,
    vec2,
};
use pretty_assertions::assert_eq;
use x11rb::protocol::{
    xinput::{Fp3232, MotionEvent},
    xkb::StateNotifyEvent,
    xproto::{ButtonPressEvent, KeyButMask, KeyPressEvent, ModMask},
};

const SCROLL_VALUATOR: u16 = 3;
const COMMAND: Modifiers = Modifiers {
    command: true,
    ..Modifiers::CTRL
};

fn input() -> Input {
    let wheel = ScrollAxis {
        number: SCROLL_VALUATOR,
        direction: Direction::Vertical,
        increment: 120.0,
        value: Some(0.0),
    };
    Input::new(
        layouts(),
        SmoothScroll::new(vec![wheel]),
        Scale::new(2.0).unwrap(),
    )
}

fn key(detail: u8, state: KeyButMask) -> KeyPressEvent {
    KeyPressEvent {
        detail,
        state,
        ..KeyPressEvent::default()
    }
}

fn button(detail: u8, (event_x, event_y): (i16, i16)) -> ButtonPressEvent {
    ButtonPressEvent {
        detail,
        event_x,
        event_y,
        time: 1000,
        ..ButtonPressEvent::default()
    }
}

fn motion(valuator: i32) -> MotionEvent {
    MotionEvent {
        time: 1000,
        event_x: 10 << 16,
        event_y: 20 << 16,
        valuator_mask: vec![1 << SCROLL_VALUATOR],
        axisvalues: vec![Fp3232 {
            integral: valuator,
            frac: 0,
        }],
        ..MotionEvent::default()
    }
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
    assert_eq!(input.key_pressed(&key(KEY_A, KeyButMask::SHIFT)), None);
    input.key_released(&key(KEY_A, KeyButMask::default()));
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
    for (detail, state, expected) in [
        (KEY_C, KeyButMask::CONTROL, Event::Copy),
        (KEY_X, KeyButMask::CONTROL, Event::Cut),
        (KEY_DELETE, KeyButMask::SHIFT, Event::Cut),
    ] {
        assert_eq!(input.key_pressed(&key(detail, state)), None);
        assert_eq!(input.take_events(), [expected]);
        assert_eq!(input.key_pressed(&key(detail, KeyButMask::default())), None);
        let events = input.take_events();
        assert!(
            matches!(events.first(), Some(Event::Key { .. })),
            "{detail}",
        );
    }
}

/// The clipboard holds something else until a frame has carried out the copy.
#[test]
fn a_paste_right_after_a_copy_waits_for_the_frame() {
    let mut input = input();
    input.key_pressed(&key(KEY_C, KeyButMask::CONTROL));
    let paste = key(KEY_V, KeyButMask::CONTROL);
    assert_eq!(input.key_pressed(&paste), None);
    assert_eq!(input.take_events(), [Event::Copy]);
    assert_eq!(input.take_postponed(), [Paste::Clipboard]);
    assert_eq!(input.key_pressed(&paste), Some(Paste::Clipboard));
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
    input.pasted(Paste::Clipboard, "one\r\ntwo".to_owned());
    let position = pos2(3.0, 4.0);
    input.pasted(Paste::PrimarySelection(position), "three".to_owned());
    input.pasted(Paste::Clipboard, String::new());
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
    input.pointer_moved((20, 41));
    input.pointer_moved((20, 41));
    assert_eq!(input.take_events(), [Event::PointerMoved(pos2(10.0, 20.5))]);
}

#[test]
fn a_click_tells_where_it_is() {
    let mut input = input();
    assert_eq!(input.button_pressed(&button(3, (20, 40))), None);
    input.button_released(&button(3, (22, 40)));
    assert_eq!(
        input.take_events(),
        [
            Event::PointerMoved(pos2(10.0, 20.0)),
            click((10.0, 20.0), PointerButton::Secondary, true),
            Event::PointerMoved(pos2(11.0, 20.0)),
            click((11.0, 20.0), PointerButton::Secondary, false),
        ],
    );
}

#[test]
fn the_side_buttons_are_told_apart_and_others_are_ignored() {
    let mut input = input();
    input.pointer_moved((0, 0));
    input.take_events();
    for detail in [8, 9, 10] {
        input.button_pressed(&button(detail, (0, 0)));
    }
    assert_eq!(
        input.take_events(),
        [
            click((0.0, 0.0), PointerButton::Extra1, true),
            click((0.0, 0.0), PointerButton::Extra2, true),
        ],
    );
}

#[test]
fn the_middle_button_asks_for_the_selected_text() {
    let paste = input().button_pressed(&button(2, (20, 40)));
    assert_eq!(paste, Some(Paste::PrimarySelection(pos2(10.0, 20.0))));
}

#[test]
fn a_drag_goes_on_outside_the_window() {
    let mut input = input();
    input.button_pressed(&button(1, (2, 2)));
    input.take_events();
    input.pointer_left();
    assert_eq!(input.take_events(), []);
    input.button_released(&button(1, (2, 2)));
    input.pointer_left();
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
    input.button_pressed(&button(1, (2, 2)));
    input.take_events();
    input.pointer_taken();
    input.pointer_taken();
    let released = click((1.0, 1.0), PointerButton::Primary, false);
    assert_eq!(input.take_events(), [released]);
}

#[test]
fn a_wheel_without_xinput_scrolls_by_its_buttons() {
    let mut input = input();
    input.pointer_moved((0, 0));
    input.take_events();
    assert_eq!(input.button_pressed(&button(5, (0, 0))), None);
    input.button_released(&button(5, (0, 0)));
    let down = wheel(MouseWheelUnit::Line, vec2(0.0, -1.0));
    assert_eq!(input.take_events(), [down]);
}

#[test]
fn a_step_that_is_reported_twice_scrolls_once() {
    let mut input = input();
    input.pointer_motion(&motion(120));
    input.button_pressed(&button(5, (10, 20)));
    assert_eq!(
        input.take_events(),
        [
            Event::PointerMoved(pos2(5.0, 10.0)),
            wheel(MouseWheelUnit::Line, vec2(0.0, -1.0)),
        ],
    );
    input.button_pressed(&ButtonPressEvent {
        time: 1001,
        ..button(5, (10, 20))
    });
    assert_eq!(input.take_events().len(), 1, "a later step");
}

#[test]
fn a_part_of_a_step_scrolls_by_points() {
    let mut input = input();
    input.pointer_motion(&motion(30));
    let scrolled = wheel(MouseWheelUnit::Point, vec2(0.0, -10.0));
    assert_eq!(input.take_events().last(), Some(&scrolled));
}

#[test]
fn scrolling_elsewhere_does_not_count() {
    let mut input = input();
    let wheel = ScrollAxis {
        number: SCROLL_VALUATOR,
        direction: Direction::Vertical,
        increment: 120.0,
        value: Some(4800.0),
    };
    input.pointer_entered((10, 20), SmoothScroll::new(vec![wheel]));
    input.take_events();
    input.pointer_motion(&motion(4800));
    assert_eq!(input.take_events(), []);
}

/// egui forgets the modifiers when the window loses the focus.
#[test]
fn held_modifiers_are_told_again_with_the_focus() {
    let mut input = input();
    let held = StateNotifyEvent {
        mods: ModMask::CONTROL,
        ..StateNotifyEvent::default()
    };
    input.modifiers_changed(&held);
    input.modifiers_changed(&held);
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
