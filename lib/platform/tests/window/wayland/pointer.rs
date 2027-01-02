use super::{
    compositor::{Behaviour, Compositor, State},
    open, open_with, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::{CursorIcon, Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2, pos2, vec2};
use gitgrs_platform::PointerTheme;
use pretty_assertions::assert_eq;
use std::fs::{create_dir_all, write};
use tempfile::{TempDir, tempdir};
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

/// The file of a pointer with one picture of 48 by 36 pixels for each height, whose bytes are
/// all the same. The pixel at 9, 6 points.
fn cursor_file(pictures: [(u32, u8); 2]) -> Vec<u8> {
    const KIND: u32 = 0xfffd_0002;
    let mut numbers = vec![16, 0x1_0000, 2];
    let mut body = Vec::new();
    for (height, byte) in pictures {
        let start = u32::try_from(40 + body.len()).unwrap();
        numbers.extend([KIND, height, start]);
        let header = [36, KIND, height, 1, 48, 36, 9, 6, 0];
        body.extend(header.into_iter().flat_map(u32::to_le_bytes));
        body.extend([byte; 48 * 36 * 4]);
    }
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    b"Xcur".iter().copied().chain(numbers).chain(body).collect()
}

/// A pointer as the compositor sees it.
#[derive(Debug, PartialEq)]
struct DrawnCursor {
    serial: u32,
    hotspot: [i32; 2],
    /// The size in the unit of the compositor.
    size: Option<(i32, i32)>,
    byte: u8,
}

fn wait_for_drawn_cursor(compositor: &Compositor, expected: &DrawnCursor) {
    compositor.wait_for(&format!("{expected:?}"), |state| {
        let (serial, surface, hotspot) = state.devices.drawn_cursor.clone()?;
        let surface = state.surface_of(&surface);
        let [byte, _, _] = *surface.shown.pixels.first()?;
        let cursor = DrawnCursor {
            serial,
            hotspot,
            size: surface.description.destination,
            byte,
        };
        (cursor == *expected).then_some(())
    });
}

/// Offers no shapes, and what else is named.
fn start_without_shapes(also_missing: &[&'static str]) -> Compositor {
    let shapes = ["wp_cursor_shape_manager_v1"];
    Compositor::start(Behaviour {
        missing: [&shapes, also_missing].concat(),
        ..Behaviour::default()
    })
}

/// Open a window that finds an arrow and a hand in its theme, which a path names.
fn open_with_theme(compositor: &Compositor) -> (TempDir, TestWindow) {
    let directory = tempdir().unwrap();
    let cursors = directory.path().join("cursors");
    create_dir_all(&cursors).unwrap();
    write(cursors.join("default"), cursor_file([(24, 1), (36, 2)])).unwrap();
    write(cursors.join("pointer"), cursor_file([(24, 3), (36, 4)])).unwrap();
    let mut options = compositor.options("Pointer");
    options.environment.pointer_theme = PointerTheme {
        name: Some(directory.path().to_str().unwrap().to_owned()),
        size: Some(24),
    };
    let window = open_with(compositor, options, Beginning::default());
    window.without_field();
    (directory, window)
}

#[test]
fn the_window_draws_the_pointer_if_the_compositor_does_not() {
    let compositor = start_without_shapes(&[]);
    let (_directory, window) = open_with_theme(&compositor);
    let serial = compositor.act(|state| state.point(30.0, 40.0));
    let mut expected = DrawnCursor {
        serial,
        hotspot: [9, 6],
        size: Some((48, 36)),
        byte: 1,
    };
    wait_for_drawn_cursor(&compositor, &expected);
    window.order(|ui, _| ui.ctx().set_cursor_icon(CursorIcon::PointingHand));
    expected.byte = 3;
    wait_for_drawn_cursor(&compositor, &expected);
    // The picture for 36 pixels is as high as the one for 24 on a screen with this scale.
    compositor.act(|state| {
        let fraction = state.window().fraction.as_ref().unwrap();
        fraction.preferred_scale(180);
    });
    expected = DrawnCursor {
        serial,
        hotspot: [6, 4],
        size: Some((32, 24)),
        byte: 4,
    };
    wait_for_drawn_cursor(&compositor, &expected);
    window.order(|ui, _| ui.ctx().set_cursor_icon(CursorIcon::None));
    wait_for_cursor(&compositor, (serial, None));
    window.close();
}

#[test]
fn a_pointer_without_viewports_has_its_own_size() {
    let compositor = start_without_shapes(&["wp_viewporter"]);
    let (_directory, window) = open_with_theme(&compositor);
    let serial = compositor.act(|state| state.point(30.0, 40.0));
    let expected = DrawnCursor {
        serial,
        hotspot: [9, 6],
        size: None,
        byte: 1,
    };
    wait_for_drawn_cursor(&compositor, &expected);
    window.close();
}

#[test]
fn the_drawn_pointer_goes_with_the_device() {
    let compositor = start_without_shapes(&[]);
    let (_directory, window) = open_with_theme(&compositor);
    compositor.act(|state| state.point(30.0, 40.0));
    compositor.wait_for("pointer", |state| (state.surfaces.len() == 2).then_some(()));
    compositor.act(|state| state.devices.unplug());
    compositor.wait_for("no pointer", |state| {
        (state.surfaces.len() == 1).then_some(())
    });
    window.close();
}
