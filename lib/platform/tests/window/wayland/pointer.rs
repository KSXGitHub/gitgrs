use super::{
    compositor::{Behaviour, Compositor, State},
    open, start,
};
use egui::{CursorIcon, Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2, pos2, vec2};
use pretty_assertions::assert_eq;
use wayland_protocols::wp::cursor_shape::v1::server::wp_cursor_shape_device_v1::Shape;
use wayland_server::protocol::wl_pointer::{Axis, AxisSource, ButtonState, WlPointer};

fn button(button: PointerButton, pressed: bool, pos: Pos2) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn a_click_arrives_where_it_is() {
    let compositor = Compositor::start(Behaviour {
        scale: 180,
        ..Behaviour::default()
    });
    let window = open(&compositor);
    for (code, expected) in [
        (0x110, PointerButton::Primary),
        (0x111, PointerButton::Secondary),
        (0x112, PointerButton::Middle),
        (0x113, PointerButton::Extra1),
        (0x114, PointerButton::Extra2),
    ] {
        compositor.act(|state| {
            state.point(30.5, 40.0);
            // No window knows this one.
            state.button(0x117, ButtonState::Pressed);
            state.button(code, ButtonState::Pressed);
            state.button(code, ButtonState::Released);
            state.stop_pointing();
        });
        let events = window.events_until("the end", |event| *event == Event::PointerGone);
        let position = pos2(30.5, 40.0);
        let click = [true, false].map(|pressed| button(expected, pressed, position));
        let [down, up] = click;
        assert_eq!(
            events,
            [Event::PointerMoved(position), down, up, Event::PointerGone],
        );
    }
    window.close();
}

/// The compositor takes a button over without a word when it begins a grab.
#[test]
fn a_button_goes_up_when_the_pointer_is_taken_away() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        state.button(0x110, ButtonState::Pressed);
        state.stop_pointing();
    });
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    let released = button(PointerButton::Primary, false, pos2(30.0, 40.0));
    assert!(events.contains(&released), "{events:?}");
    window.close();
}

/// Scroll in a window, and return what the app is told.
fn scrolled(scroll: impl Fn(&WlPointer)) -> (MouseWheelUnit, Vec2) {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        let pointer = state.devices.pointer.as_ref().unwrap();
        scroll(pointer);
        pointer.frame();
    });
    let events = window.events_until("the wheel", |event| {
        matches!(event, Event::MouseWheel { .. })
    });
    window.close();
    match events.last() {
        Some(Event::MouseWheel { unit, delta, .. }) => (*unit, *delta),
        other => panic!("{other:?}"),
    }
}

/// A wheel tells its steps and a length, of which the steps count.
#[test]
fn a_step_of_a_wheel_is_a_line() {
    let wheel = scrolled(|pointer| {
        pointer.axis_source(AxisSource::Wheel);
        pointer.axis_value120(Axis::VerticalScroll, 240);
        pointer.axis(0, Axis::VerticalScroll, 20.0);
    });
    assert_eq!(wheel, (MouseWheelUnit::Line, vec2(0.0, -2.0)));
}

#[test]
fn a_part_of_a_step_scrolls_by_points() {
    let wheel = scrolled(|pointer| {
        pointer.axis_source(AxisSource::Wheel);
        pointer.axis_value120(Axis::HorizontalScroll, 30);
        pointer.axis(0, Axis::HorizontalScroll, 2.5);
    });
    assert_eq!(wheel, (MouseWheelUnit::Point, vec2(-10.0, 0.0)));
}

#[test]
fn a_finger_scrolls_both_ways_at_once() {
    let finger = scrolled(|pointer| {
        pointer.axis_source(AxisSource::Finger);
        pointer.axis(0, Axis::VerticalScroll, 3.0);
        pointer.axis(0, Axis::HorizontalScroll, -4.5);
    });
    assert_eq!(finger, (MouseWheelUnit::Point, vec2(4.5, -3.0)));
}

fn wait_for_cursor(compositor: &Compositor, expected: (u32, Option<Shape>)) {
    compositor.wait_for(&format!("cursor {expected:?}"), |state| {
        (state.devices.cursor == Some(expected)).then_some(())
    });
}

#[test]
fn the_pointer_has_the_shape_that_the_app_wants() {
    let compositor = start();
    let window = open(&compositor);
    window.without_field();
    let serial = compositor.act(|state| state.point(30.0, 40.0));
    wait_for_cursor(&compositor, (serial, Some(Shape::Default)));
    for (icon, shape) in [
        (CursorIcon::PointingHand, Some(Shape::Pointer)),
        (CursorIcon::None, None),
        (CursorIcon::ResizeColumn, Some(Shape::ColResize)),
    ] {
        window.order(move |ui, _| ui.ctx().set_cursor_icon(icon));
        wait_for_cursor(&compositor, (serial, shape));
    }
    // A pointer that comes back has no shape.
    let serial = compositor.act(|state: &mut State| {
        state.stop_pointing();
        state.point(30.0, 40.0)
    });
    compositor.wait_for("cursor of the new serial", |state| {
        state.devices.cursor.filter(|(last, _)| *last == serial)
    });
    window.close();
}
