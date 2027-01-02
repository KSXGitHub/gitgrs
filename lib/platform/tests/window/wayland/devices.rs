use super::{
    compositor::{Behaviour, Compositor, State, seat::KEY_A},
    open, start,
};
use egui::{Event, PointerButton, pos2};
use gitgrs_platform::Scale;
use wayland_server::{
    Resource,
    protocol::{wl_keyboard::KeyState, wl_output::WlOutput, wl_pointer::ButtonState},
};

/// Wait until the window has given every object of a list back.
fn wait_for_return<Object: Resource>(
    compositor: &Compositor,
    objects: impl Fn(&State) -> &Vec<Object>,
) {
    compositor.wait_for("return of the objects", |state| {
        let objects = objects(state);
        (!objects.is_empty() && !objects.iter().any(Resource::is_alive)).then_some(())
    });
}

#[test]
fn a_user_who_leaves_takes_the_devices_along() {
    let compositor = start();
    let window = open(&compositor);
    window.wait_for("the focus", |report| report.state.is_focused);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        state.button(0x110, ButtonState::Pressed);
        state.unplug_seat();
    });
    wait_for_return(&compositor, |state| &state.devices.seats);
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    let is_release = |event: &Event| {
        matches!(
            event,
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                ..
            }
        )
    };
    assert!(events.iter().any(is_release), "{events:?}");
    window.wait_for("no focus", |report| !report.state.is_focused);
    // Another user comes.
    compositor.act(|state| {
        state.devices.pointer = None;
        state.devices.keyboard = None;
        state.plug_seat();
    });
    compositor.wait_for("new devices", |state| {
        let devices = &state.devices;
        (devices.pointer.is_some() && devices.keyboard.is_some()).then_some(())
    });
    compositor.act(|state| {
        state.point(30.0, 40.0);
        state.focus(true);
        state.key(KEY_A, KeyState::Pressed);
        state.key(KEY_A, KeyState::Released);
    });
    let events = window.events_until("the letter", |event| matches!(event, Event::Text(_)));
    assert!(events.contains(&Event::PointerMoved(pos2(30.0, 40.0))));
    window.close();
}

/// Let the window be on the monitor that was plugged in last, and on no other one.
fn enter_last_output(state: &mut State) {
    let outputs = state.devices.plugged.outputs.clone();
    let (last, others) = outputs.split_last().unwrap();
    let surface = &state.window().surface;
    let alive = others.iter().filter(|output| output.is_alive());
    alive.for_each(|output| surface.leave(output));
    surface.enter(last);
}

#[test]
fn a_window_takes_the_scale_of_the_monitor_that_it_is_on() {
    let compositor = Compositor::start(Behaviour {
        missing: vec!["wp_fractional_scale_manager_v1"],
        scale: 240,
        ..Behaviour::default()
    });
    let window = open(&compositor);
    let scale = |factor| Scale::new(factor).unwrap();
    compositor.act(enter_last_output);
    window.wait_for("the scale", |report| report.state.scale == scale(2.0));
    compositor.act(|state| {
        state.behaviour.scale = 360;
        state.plug_output();
    });
    compositor.wait_for("second monitor", |state| {
        (state.devices.plugged.outputs.len() == 2).then_some(())
    });
    compositor.act(enter_last_output);
    window.wait_for("the other scale", |report| report.state.scale == scale(3.0));
    window.close();
}

#[test]
fn a_monitor_that_is_gone_is_forgotten() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(State::unplug_output);
    wait_for_return::<WlOutput>(&compositor, |state| &state.devices.plugged.outputs);
    window.close();
}
