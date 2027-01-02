use super::Pointer;
use crate::{
    window_system::{InputEvent, ScrollDelta},
    x11::scroll::{Direction, ScrollAxis, SmoothScroll},
};
use egui::{PointerButton, vec2};
use pretty_assertions::assert_eq;
use x11rb::protocol::{
    xinput::{Fp3232, MotionEvent},
    xproto::{ButtonPressEvent, Timestamp},
};

const SCROLL_VALUATOR: u16 = 3;
const TIME: Timestamp = 1000;
const WHEEL_UP: u8 = 4;
const WHEEL_DOWN: u8 = 5;

fn wheel(value: f64) -> SmoothScroll {
    SmoothScroll::new(vec![ScrollAxis {
        number: SCROLL_VALUATOR,
        direction: Direction::Vertical,
        increment: 120.0,
        value: Some(value),
    }])
}

fn button(detail: u8, time: Timestamp) -> ButtonPressEvent {
    ButtonPressEvent {
        detail,
        time,
        ..ButtonPressEvent::default()
    }
}

fn motion(valuator: i32) -> MotionEvent {
    MotionEvent {
        time: TIME,
        valuator_mask: vec![1 << SCROLL_VALUATOR],
        axisvalues: vec![Fp3232 {
            integral: valuator,
            frac: 0,
        }],
        ..MotionEvent::default()
    }
}

fn scrolled(event: Option<InputEvent>) -> Option<ScrollDelta> {
    match event {
        Some(InputEvent::Scrolled(delta)) => Some(delta),
        _ => None,
    }
}

#[test]
fn the_side_buttons_are_told_apart_and_others_are_ignored() {
    let pointer = Pointer::new(SmoothScroll::default());
    for (detail, expected) in [
        (1, Some(PointerButton::Primary)),
        (2, Some(PointerButton::Middle)),
        (3, Some(PointerButton::Secondary)),
        (8, Some(PointerButton::Extra1)),
        (9, Some(PointerButton::Extra2)),
        (10, None),
    ] {
        let pressed = match pointer.button_pressed(&button(detail, TIME)) {
            Some(InputEvent::ButtonPressed(button)) => Some(button),
            _ => None,
        };
        let released = match pointer.button_released(&button(detail, TIME)) {
            Some(InputEvent::ButtonReleased(button)) => Some(button),
            _ => None,
        };
        assert_eq!((pressed, released), (expected, expected), "{detail}");
    }
}

#[test]
fn a_wheel_without_xinput_scrolls_by_its_buttons() {
    let pointer = Pointer::new(SmoothScroll::default());
    for (detail, lines) in [(WHEEL_UP, 1.0), (WHEEL_DOWN, -1.0)] {
        let press = button(detail, TIME);
        let step = ScrollDelta::Steps(vec2(0.0, lines));
        assert_eq!(scrolled(pointer.button_pressed(&press)), Some(step));
        assert!(pointer.button_released(&press).is_none());
    }
}

#[test]
fn a_step_that_is_reported_twice_scrolls_once() {
    let mut pointer = Pointer::new(wheel(0.0));
    let down = Some(ScrollDelta::Steps(vec2(0.0, -1.0)));
    assert_eq!(pointer.scrolled(&motion(120)), down);
    let repeated = pointer.button_pressed(&button(WHEEL_DOWN, TIME));
    assert!(repeated.is_none());
    let later = pointer.button_pressed(&button(WHEEL_DOWN, TIME + 1));
    assert_eq!(scrolled(later), down);
}

#[test]
fn a_part_of_a_step_scrolls_by_points() {
    let mut pointer = Pointer::new(wheel(0.0));
    let part = ScrollDelta::Points(vec2(0.0, -10.0));
    assert_eq!(pointer.scrolled(&motion(30)), Some(part));
}

#[test]
fn scrolling_elsewhere_does_not_count() {
    let mut pointer = Pointer::new(wheel(0.0));
    pointer.set_scrolling(wheel(4800.0));
    assert_eq!(pointer.scrolled(&motion(4800)), None);
}
