use super::{
    compositor::{Behaviour, Compositor, State, seat::KEY_A},
    open,
    picture::count_frames,
    start,
};
use egui::Event;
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

/// Take the devices away whose button is down, and see that another user has some. Nobody
/// else uses the window before.
fn check_change_of_users(is_other_there: bool) {
    let compositor = start();
    let window = open(&compositor);
    window.wait_for("the focus", |report| report.state.is_focused);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        state.button(0x110, ButtonState::Pressed);
        if is_other_there {
            state.plug_seat();
        }
    });
    window.settle();
    assert_eq!(compositor.act(|state| state.devices.seats.len()), 1);
    compositor.act(State::unplug_seat);
    window.wait_for("no focus", |report| !report.state.is_focused);
    if !is_other_there {
        compositor.act(State::plug_seat);
    }
    compositor.wait_for("new devices", |state| {
        let devices = &state.devices;
        (devices.pointer.is_some() && devices.keyboard.is_some()).then_some(())
    });
    compositor.act(|state| {
        assert!(!state.devices.seats[0].is_alive());
        state.point(30.0, 40.0);
        state.focus(true);
        state.key(KEY_A, KeyState::Pressed);
        state.key(KEY_A, KeyState::Released);
    });
    window.wait_for("the letter", |report| report.text == "a");
    window.close();
}

#[test]
fn another_user_takes_the_place_of_one_who_leaves() {
    for is_other_there in [false, true] {
        check_change_of_users(is_other_there);
    }
}

#[test]
fn a_button_goes_up_when_the_mouse_is_pulled_out() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        state.point(30.0, 40.0);
        state.button(0x110, ButtonState::Pressed);
        state.unplug_seat();
    });
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    let is_release = |event: &Event| matches!(event, Event::PointerButton { pressed: false, .. });
    assert!(events.iter().any(is_release), "{events:?}");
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
    for (parts, factor, count) in [(360, 3.0, 2), (120, 1.0, 3)] {
        compositor.act(|state| {
            state.behaviour.scale = parts;
            state.plug_output();
        });
        compositor.wait_for("another monitor", |state| {
            (state.devices.plugged.outputs.len() == count).then_some(())
        });
        compositor.act(enter_last_output);
        window.wait_for("its scale", |report| report.state.scale == scale(factor));
    }
    // The user sets the monitor to another scale.
    compositor.act(|state| {
        let output = state.devices.plugged.outputs.last().unwrap();
        output.scale(2);
        output.done();
    });
    window.wait_for("the new scale", |report| report.state.scale == scale(2.0));
    window.close();
}

/// The window is sharp on both, and no larger than needed once the finer one is gone.
#[test]
fn a_window_on_two_monitors_has_the_larger_scale_of_them() {
    let compositor = Compositor::start(Behaviour {
        missing: vec!["wp_fractional_scale_manager_v1"],
        ..Behaviour::default()
    });
    let window = open(&compositor);
    compositor.act(|state| {
        state.behaviour.scale = 240;
        state.plug_output();
    });
    compositor.wait_for("another monitor", |state| {
        (state.devices.plugged.outputs.len() == 2).then_some(())
    });
    compositor.act(|state| {
        let outputs = state.devices.plugged.outputs.clone();
        let surface = &state.window().surface;
        outputs.iter().for_each(|output| surface.enter(output));
    });
    window.wait_for("the larger scale", |report| {
        report.state.scale == Scale::new(2.0).unwrap()
    });
    compositor.act(State::unplug_output);
    window.wait_for("the scale that is left", |report| {
        report.state.scale == Scale::ONE
    });
    window.close();
}

/// Most frames would be drawn for nothing otherwise.
#[test]
fn a_window_draws_as_often_as_its_monitor_shows_a_picture() {
    let compositor = Compositor::start(Behaviour {
        refresh_rate: 24_000,
        ..Behaviour::default()
    });
    let window = open(&compositor);
    compositor.act(enter_last_output);
    // Its text would take longer to draw than the picture of a fast monitor is shown.
    window.without_field();
    window.order(|ui, _| ui.ctx().request_repaint());
    // The monitor shows 10 in this time. A usual one shows 24.
    let count = count_frames(&window);
    assert!((1..=16).contains(&count), "{count}");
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
