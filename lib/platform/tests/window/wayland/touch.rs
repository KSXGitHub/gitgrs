use super::{
    compositor::{Compositor, surface::Wish},
    open, open_with, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::{Button, Event, Id, Modifiers, PointerButton, Rect, Slider, Ui, pos2, vec2};
use pretty_assertions::assert_eq;
use wayland_server::{Resource, protocol::wl_seat::Capability};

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
        touch.up(5, 0, 4);
        touch.motion(0, 3, 35.0, 45.0);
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

/// How often the button was clicked, and where the slider is.
type Widgets = (u32, f32);

fn draw_widgets(ui: &mut Ui) {
    let (mut clicks, mut value) = ui.data(|data| data.get_temp(Id::NULL).unwrap_or_default());
    let area = |top| Rect::from_min_size(pos2(10.0, top), vec2(200.0, 40.0));
    if ui.put(area(10.0), Button::new("Delete")).clicked() {
        clicks += 1;
    }
    ui.put(area(60.0), Slider::new(&mut value, 0.0..=100.0));
    ui.data_mut(|data| data.insert_temp::<Widgets>(Id::NULL, (clicks, value)));
}

fn widgets(window: &TestWindow) -> Widgets {
    window.settle();
    window.ask(|ui| ui.data(|data| data.get_temp(Id::NULL).unwrap()))
}

fn open_widgets(compositor: &Compositor) -> TestWindow {
    let beginning = Beginning {
        scene: Some(draw_widgets),
        ..Beginning::default()
    };
    open_with(compositor, compositor.options("Widgets"), beginning)
}

#[test]
fn a_cancelled_touch_is_no_click() {
    let compositor = start();
    let window = open_widgets(&compositor);
    for (is_cancelled, clicks) in [(true, 0), (false, 1)] {
        compositor.act(|state| state.touch(1, 50.0, 30.0));
        assert_eq!(widgets(&window).0, 0);
        compositor.act(|state| {
            let touch = state.devices.touch.as_ref().unwrap();
            match is_cancelled {
                true => touch.cancel(),
                false => touch.up(0, 0, 1),
            }
            touch.frame();
        });
        assert_eq!(widgets(&window).0, clicks);
    }
    window.close();
}

#[test]
fn what_is_dragged_stays_where_it_is_when_the_touch_is_cancelled() {
    let compositor = start();
    let window = open_widgets(&compositor);
    compositor.act(|state| state.touch(1, 50.0, 80.0));
    window.settle();
    compositor.act(|state| {
        let touch = state.devices.touch.as_ref().unwrap();
        touch.motion(0, 1, 70.0, 80.0);
        touch.frame();
    });
    let (_, before) = widgets(&window);
    assert!((10.0..90.0).contains(&before), "{before}");
    compositor.act(|state| state.devices.touch.as_ref().unwrap().cancel());
    assert_eq!(widgets(&window), (0, before));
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

/// A compositor would go on to tell it of every finger, and each would press twice once the
/// screen is back.
#[test]
fn a_touchscreen_that_is_gone_is_given_back() {
    let compositor = start();
    let window = open(&compositor);
    window.without_field();
    let give = |capabilities| {
        compositor.act(|state| {
            let seats = state.devices.seats.iter();
            seats.for_each(|seat| seat.capabilities(capabilities));
        });
    };
    let before = compositor.act(|state| state.devices.touch.clone().unwrap());
    give(Capability::Keyboard);
    compositor.wait_for("end of the screen", |_| (!before.is_alive()).then_some(()));
    give(Capability::Keyboard | Capability::Touch);
    compositor.wait_for("another screen", |state| {
        let touch = state.devices.touch.as_ref();
        touch.filter(|touch| **touch != before).map(drop)
    });
    compositor.act(|state| state.touch(1, 30.0, 40.0));
    window.events_until("the press", |event| *event == button(true, (30.0, 40.0)));
    window.close();
}
