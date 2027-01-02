use super::{
    compositor::{
        Behaviour, Compositor, State,
        seat::{Devices, KEY_A},
    },
    open, open_with, start,
};
use crate::{
    pointers::{cursor_file, run_with_themes},
    probe::{Beginning, TestWindow},
};
use egui::{CursorIcon, Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2, pos2, vec2};
use gitgrs_platform::PointerTheme;
use pretty_assertions::assert_eq;
use std::fs::{create_dir_all, write};
use tempfile::{TempDir, tempdir};
use wayland_protocols::wp::cursor_shape::v1::server::wp_cursor_shape_device_v1::Shape;
use wayland_server::{
    Resource,
    protocol::{
        wl_keyboard::KeyState,
        wl_pointer::{Axis, AxisSource, ButtonState, WlPointer},
    },
};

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

/// A pointer as the compositor sees it.
#[derive(Debug, PartialEq)]
struct DrawnCursor {
    serial: u32,
    hotspot: [i32; 2],
    /// The size in the unit of the compositor.
    size: [i32; 2],
    byte: u8,
}

fn wait_for_drawn_cursor(compositor: &Compositor, expected: &DrawnCursor) {
    compositor.wait_for(&format!("{expected:?}"), |state| {
        let (serial, surface, hotspot) = state.devices.drawn_cursor.clone()?;
        let surface = state.surface_of(&surface);
        let [byte, _, _] = *surface.shown.pixels.first()?;
        let size = [surface.shown.width, surface.shown.height];
        let cursor = DrawnCursor {
            serial,
            hotspot,
            size: size.map(|side| i32::try_from(side).unwrap() / surface.description.buffer_scale),
            byte,
        };
        (cursor == *expected).then_some(())
    });
}

fn start_without_shapes() -> Compositor {
    Compositor::start(Behaviour {
        missing: vec!["wp_cursor_shape_manager_v1"],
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
    let compositor = start_without_shapes();
    let (_directory, window) = open_with_theme(&compositor);
    let serial = compositor.act(|state| state.point(30.0, 40.0));
    let mut expected = DrawnCursor {
        serial,
        hotspot: [9, 6],
        size: [48, 36],
        byte: 1,
    };
    wait_for_drawn_cursor(&compositor, &expected);
    window.order(|ui, _| ui.ctx().set_cursor_icon(CursorIcon::PointingHand));
    expected.byte = 3;
    wait_for_drawn_cursor(&compositor, &expected);
    // The picture for 36 pixels is enlarged to the 48 that two times 24 take.
    compositor.act(|state| {
        let fraction = state.window().fraction.as_ref().unwrap();
        fraction.preferred_scale(180);
    });
    expected = DrawnCursor {
        serial,
        hotspot: [6, 4],
        size: [32, 24],
        byte: 4,
    };
    wait_for_drawn_cursor(&compositor, &expected);
    window.order(|ui, _| ui.ctx().set_cursor_icon(CursorIcon::None));
    wait_for_cursor(&compositor, (serial, None));
    window.close();
}

#[test]
#[ignore = "needs the environment that another test gives it"]
fn the_built_in_arrow_is_drawn() {
    let compositor = start_without_shapes();
    let window = open(&compositor);
    window.without_field();
    let serial = compositor.act(|state| state.point(30.0, 40.0));
    let arrow = DrawnCursor {
        serial,
        hotspot: [0, 0],
        size: [11, 16],
        byte: 0,
    };
    wait_for_drawn_cursor(&compositor, &arrow);
    window.close();
}

/// The pointer could not be seen over the window otherwise.
#[test]
fn there_is_an_arrow_where_no_theme_can_be_used() {
    let themes = tempdir().unwrap();
    let test = "wayland::pointer::the_built_in_arrow_is_drawn";
    run_with_themes(test, themes.path());
    // For a pointer of one pixel, this picture is far too large.
    let shapes = themes.path().join("default/cursors");
    create_dir_all(&shapes).unwrap();
    write(shapes.join("default"), cursor_file([(1, 7), (1, 7)])).unwrap();
    run_with_themes(test, themes.path());
}

#[test]
fn the_drawn_pointer_goes_with_the_device() {
    let compositor = start_without_shapes();
    let (_directory, window) = open_with_theme(&compositor);
    compositor.act(|state| state.point(30.0, 40.0));
    compositor.wait_for("pointer", |state| (state.surfaces.len() == 2).then_some(()));
    compositor.act(|state| state.devices.unplug());
    compositor.wait_for("no pointer", |state| {
        (state.surfaces.len() == 1).then_some(())
    });
    window.close();
}

#[test]
fn a_motion_arrives() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        let pointer = state.devices.pointer.as_ref().unwrap();
        pointer.motion(0, 35.0, 45.0);
        pointer.frame();
        state.stop_pointing();
    });
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    let moved = [pos2(30.0, 40.0), pos2(35.0, 45.0)].map(Event::PointerMoved);
    assert_eq!(events, [&moved[..], &[Event::PointerGone]].concat());
    window.close();
}

/// Scroll with a pointer of an old version, and return the first thing that the app is told.
fn scrolled_with_version(
    version: u32,
    scroll: impl Fn(&WlPointer),
) -> Option<(MouseWheelUnit, Vec2)> {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.unplug_seat();
        state.plug_old_seat(version);
    });
    compositor.wait_for("old pointer", |state| state.devices.pointer.clone());
    compositor.act(|state| {
        let serial = state.next_serial();
        let surface = state.window().surface.clone();
        let pointer = state.devices.pointer.as_ref().unwrap();
        pointer.enter(serial, &surface, 30.0, 40.0);
        scroll(pointer);
    });
    let events = window.events_until("the wheel", |event| {
        matches!(event, Event::MouseWheel { .. })
    });
    window.close();
    events.into_iter().find_map(|event| match event {
        Event::MouseWheel { unit, delta, .. } => Some((unit, delta)),
        _ => None,
    })
}

/// Before version 5 of the protocol, nothing says which events belong together.
#[test]
fn an_old_pointer_scrolls_without_frames() {
    let scrolled = scrolled_with_version(4, |pointer| {
        pointer.axis(0, Axis::VerticalScroll, 3.0);
    });
    assert_eq!(scrolled, Some((MouseWheelUnit::Point, vec2(0.0, -3.0))));
    let scrolled = scrolled_with_version(5, |pointer| {
        pointer.axis(0, Axis::VerticalScroll, 15.0);
        pointer.axis_discrete(Axis::VerticalScroll, 1);
        pointer.frame();
    });
    assert_eq!(scrolled, Some((MouseWheelUnit::Line, vec2(0.0, -1.0))));
}

#[test]
fn nothing_is_asked_of_the_pointer_outside_the_window() {
    let compositor = start();
    let window = open(&compositor);
    window.without_field();
    let serial = compositor.act(|state| state.point(30.0, 40.0));
    wait_for_cursor(&compositor, (serial, Some(Shape::Default)));
    compositor.act(|state| {
        state.stop_pointing();
        state.devices.cursor = None;
    });
    window.order(|ui, _| ui.ctx().set_cursor_icon(CursorIcon::Help));
    window.settle();
    assert_eq!(compositor.act(|state| state.devices.cursor), None);
    window.close();
}

/// A finger that is down stays so until the window is told otherwise.
#[test]
fn devices_that_are_pulled_out_are_given_back() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.touch(1, 30.0, 40.0);
        state.devices.unplug();
    });
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    let released = button(PointerButton::Primary, false, pos2(30.0, 40.0));
    assert!(events.contains(&released), "{events:?}");
    compositor.wait_for("return of the devices", |state| {
        let Devices { pointer, touch, .. } = &state.devices;
        let is_pointer_gone = !pointer.as_ref()?.is_alive();
        (is_pointer_gone && !touch.as_ref()?.is_alive()).then_some(())
    });
    window.close();
}

/// The compositor says it again when the user plugs in a second keyboard, for example.
#[test]
fn devices_that_stay_are_not_asked_for_again() {
    let compositor = start();
    let window = open(&compositor);
    let devices = |state: &mut State| {
        let Devices {
            pointer,
            keyboard,
            touch,
            ..
        } = &state.devices;
        (pointer.clone(), keyboard.clone(), touch.clone())
    };
    let before = compositor.act(devices);
    compositor.act(|state| state.devices.tell_capabilities());
    window.settle();
    assert!(compositor.act(devices) == before);
    compositor.act(|state| {
        state.key(KEY_A, KeyState::Pressed);
        state.key(KEY_A, KeyState::Released);
    });
    window.wait_for("the letter", |report| report.text == "a");
    window.close();
}

#[test]
fn the_devices_stay_when_a_monitor_goes() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(State::unplug_output);
    compositor.wait_for("return of the monitor", |state| {
        let mut outputs = state.devices.plugged.outputs.iter();
        (!outputs.any(Resource::is_alive)).then_some(())
    });
    window.settle();
    compositor.act(|state| {
        let seats = &state.devices.seats;
        assert!(seats.len() == 1 && seats[0].is_alive());
    });
    window.close();
}
