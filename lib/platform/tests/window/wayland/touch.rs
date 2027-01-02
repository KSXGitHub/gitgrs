use super::{compositor::surface::Wish, open, start};
use egui::{Event, Modifiers, PointerButton, pos2};
use pretty_assertions::assert_eq;

fn button(pressed: bool, (left, top): (f32, f32)) -> Event {
    Event::PointerButton {
        pos: pos2(left, top),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// A second finger would make the pointer jump between the two.
#[test]
fn the_first_finger_is_the_pointer() {
    let compositor = start();
    let window = open(&compositor);
    window.without_field();
    compositor.act(|state| {
        state.touch(3, 30.0, 40.0);
        state.touch(4, 200.0, 200.0);
        let touch = state.devices.touch.as_ref().unwrap();
        touch.motion(0, 4, 210.0, 210.0);
        touch.motion(0, 3, 35.0, 45.0);
        touch.up(5, 0, 4);
        touch.up(6, 0, 3);
        touch.frame();
    });
    let events = window.events_until("the end", |event| *event == Event::PointerGone);
    assert_eq!(
        events,
        [
            Event::PointerMoved(pos2(30.0, 40.0)),
            button(true, (30.0, 40.0)),
            Event::PointerMoved(pos2(35.0, 45.0)),
            button(false, (35.0, 45.0)),
            Event::PointerGone,
        ],
    );
    window.close();
}

/// A compositor cancels a touch when it makes a gesture of it.
#[test]
fn a_cancelled_touch_ends_and_the_next_finger_points() {
    let compositor = start();
    let window = open(&compositor);
    for finger in [1, 2] {
        compositor.act(|state| {
            state.touch(finger, 30.0, 40.0);
            state.devices.touch.as_ref().unwrap().cancel();
        });
        let events = window.events_until("the end", |event| *event == Event::PointerGone);
        assert!(events.contains(&button(true, (30.0, 40.0))), "{events:?}");
    }
    window.close();
}

#[test]
fn a_finger_moves_the_window() {
    let compositor = start();
    let window = open(&compositor);
    let serial = compositor.act(|state| state.touch(1, 30.0, 10.0));
    window.events_until("the press", |event| *event == button(true, (30.0, 10.0)));
    window.order(|_, window| window.begin_move());
    let wishes = compositor.wait_for("move", |state| {
        let wishes = state.window().wishes.clone();
        (!wishes.is_empty()).then_some(wishes)
    });
    assert_eq!(wishes, [Wish::Move(serial)]);
    window.events_until("the release", |event| *event == button(false, (30.0, 10.0)));
    compositor.act(|state| {
        state.devices.touch.as_ref().unwrap().cancel();
        state.touch(2, 50.0, 60.0);
    });
    let events = window.events_until("the next", |event| *event == button(true, (50.0, 60.0)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::PointerButton { pressed: false, .. })),
    );
    window.close();
}
