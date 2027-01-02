use super::{
    compositor::{Behaviour, Compositor, State, surface::Wish},
    open, open_scene, open_with, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::{pos2, vec2};
use gitgrs_platform::{Decorations, ResizeEdge, WindowOptions};
use pretty_assertions::assert_eq;
use wayland_protocols::xdg::{
    decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
    shell::server::xdg_toplevel::{ResizeEdge as Edge, State as ToplevelState, WmCapabilities},
};
use wayland_server::protocol::wl_pointer::ButtonState;

const LEFT_BUTTON: u32 = 0x110;

fn take_wishes(compositor: &Compositor, count: usize) -> Vec<Wish> {
    compositor.wait_for("wish", |state| {
        let wishes = &mut state.window().wishes;
        (wishes.len() >= count).then(|| std::mem::take(wishes))
    })
}

#[test]
fn a_window_introduces_itself_to_the_desktop() {
    let compositor = start();
    let options = WindowOptions {
        min_size: vec2(200.0, 100.0),
        ..compositor.options("Bản sao")
    };
    let window = open_with(&compositor, options, Beginning::default());
    compositor.act(|state| {
        let description = &state.window().description;
        assert_eq!(description.title, "Bản sao");
        assert_eq!(description.app_id, "gitgrs-test");
        assert_eq!(description.min_size, (200, 100));
        assert_eq!(description.decoration, Some(Mode::ClientSide));
    });
    window.order(|_, window| window.set_title("Lịch\0 sử"));
    compositor.wait_for("new title", |state| {
        (state.window().description.title == "Lịch sử").then_some(())
    });
    window.order(|_, window| window.set_title("ử".repeat(10_000)));
    compositor.wait_for("cut title", |state| {
        (state.window().description.title == "ử".repeat(512)).then_some(())
    });
    window.close();
}

#[test]
fn a_window_begins_as_its_options_say() {
    let compositor = start();
    let options = WindowOptions {
        is_maximized: true,
        decorations: Decorations::Server,
        ..compositor.options("Options")
    };
    let window = open_with(&compositor, options, Beginning::default());
    assert_eq!(take_wishes(&compositor, 1), [Wish::Maximized(true)]);
    let decoration = compositor.act(|state| state.window().description.decoration);
    assert_eq!(decoration, Some(Mode::ServerSide));
    window.close();
}

#[test]
fn a_window_begins_no_larger_than_the_room_on_the_screen() {
    for (bounds, scale, expected) in [
        ((380, 250), 120, (380, 250)),
        ((1000, 250), 180, (600, 375)),
        ((0, 0), 120, (400, 300)),
        // The window does not become smaller than it can be.
        ((100, 100), 120, (360, 240)),
    ] {
        let compositor = Compositor::start(Behaviour {
            bounds,
            scale,
            ..Behaviour::default()
        });
        let window = open(&compositor);
        wait_for_size(&compositor, expected);
        window.close();
    }
}

/// Wait until the window has a size.
fn wait_for_size(compositor: &Compositor, expected: (usize, usize)) {
    compositor.wait_for(&format!("window of {expected:?}"), |state| {
        let shown = &state.window().shown;
        ((shown.width, shown.height) == expected).then_some(())
    });
}

#[test]
fn the_room_on_the_screen_does_not_change_a_size_later() {
    let compositor = Compositor::start(Behaviour {
        bounds: (380, 250),
        ..Behaviour::default()
    });
    let window = open(&compositor);
    wait_for_size(&compositor, (380, 250));
    // There is more room now, and the window does not grow by itself.
    compositor.act(|state| {
        state.behaviour.bounds = (600, 500);
        state.configure((0, 0), &[]);
    });
    window.settle();
    wait_for_size(&compositor, (380, 250));
    // The user makes the window larger than the room, and comes back to that size.
    for (size, states, expected) in [
        ((900, 700), &[][..], (900, 700)),
        ((600, 500), &[ToplevelState::Maximized], (600, 500)),
        ((0, 0), &[], (900, 700)),
    ] {
        compositor.act(|state| state.configure(size, states));
        wait_for_size(&compositor, expected);
    }
    window.close();
}

/// The size of the last session can be that of a larger screen.
#[test]
fn a_window_that_begins_maximised_returns_to_a_size_within_the_screen() {
    let compositor = Compositor::start(Behaviour {
        bounds: (380, 250),
        configures: false,
        ..Behaviour::default()
    });
    let options = WindowOptions {
        is_maximized: true,
        ..compositor.options("Maximised")
    };
    let window = TestWindow::start(options, Beginning::default());
    compositor.wait_for("window", |state| (!state.surfaces.is_empty()).then_some(()));
    for (size, states, expected) in [
        ((700, 500), &[ToplevelState::Maximized][..], (700, 500)),
        ((0, 0), &[], (380, 250)),
    ] {
        compositor.act(|state| state.configure(size, states));
        wait_for_size(&compositor, expected);
    }
    window.close();
}

/// Change the scale of a window without naming a size.
fn rescale(compositor: &Compositor, parts: u32) {
    compositor.act(|state| {
        let window = state.window();
        window.fraction.as_ref().unwrap().preferred_scale(parts);
    });
}

#[test]
fn another_scale_keeps_the_window_within_the_screen() {
    let compositor = Compositor::start(Behaviour {
        bounds: (380, 250),
        ..Behaviour::default()
    });
    let window = open(&compositor);
    wait_for_size(&compositor, (380, 250));
    rescale(&compositor, 180);
    wait_for_size(&compositor, (570, 375));
    window.close();
}

#[test]
fn another_scale_keeps_a_window_maximised() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| state.configure((700, 500), &[ToplevelState::Maximized]));
    wait_for_size(&compositor, (700, 500));
    rescale(&compositor, 180);
    wait_for_size(&compositor, (1050, 750));
    window.close();
}

/// A size of zero lets the window choose, which takes the size that it had before.
#[test]
fn a_window_returns_to_the_size_it_had_before_it_was_maximised() {
    let compositor = start();
    let window = open(&compositor);
    for (size, states, expected, is_maximized) in [
        ((500, 350), &[][..], vec2(500.0, 350.0), false),
        (
            (1366, 960),
            &[ToplevelState::Maximized],
            vec2(1366.0, 960.0),
            true,
        ),
        (
            (683, 960),
            &[ToplevelState::TiledLeft],
            vec2(683.0, 960.0),
            false,
        ),
        ((0, 0), &[], vec2(500.0, 350.0), false),
    ] {
        compositor.act(|state| state.configure(size, states));
        let report = window.wait_for("the size", |report| report.state.size == expected);
        assert_eq!(report.state.is_maximized, is_maximized);
        compositor.wait_for("answer", |state| {
            state.window().has_acknowledged().then_some(())
        });
    }
    window.close();
}

/// A compositor waits for an answer even if nothing looks different.
#[test]
fn a_wish_that_changes_nothing_is_acknowledged() {
    let compositor = start();
    // A field would draw its cursor sooner or later, which answers as well.
    let window = open_scene(&compositor, compositor.options("Answer"));
    window.settle();
    compositor.act(|state| state.configure((400, 300), &[]));
    compositor.wait_for("answer", |state| {
        state.window().has_acknowledged().then_some(())
    });
    window.close();
}

#[test]
fn the_buttons_of_the_title_bar_reach_the_compositor() {
    let compositor = start();
    let window = open(&compositor);
    window.order(|_, window| window.toggle_maximize());
    assert_eq!(take_wishes(&compositor, 1), [Wish::Maximized(true)]);
    compositor.act(|state| state.configure((1366, 960), &[ToplevelState::Maximized]));
    window.wait_for("the state", |report| report.state.is_maximized);
    window.order(|_, window| {
        window.toggle_maximize();
        window.minimize();
    });
    assert_eq!(
        take_wishes(&compositor, 2),
        [Wish::Maximized(false), Wish::Minimized],
    );
    window.close();
}

/// The compositor takes a drag over only with the press that began it.
#[test]
fn a_drag_is_handed_over_with_its_press() {
    let compositor = start();
    let window = open(&compositor);
    window.order(|_, window| {
        window.begin_move();
        window.begin_resize(ResizeEdge::East);
    });
    window.settle();
    assert_eq!(compositor.act(|state| state.window().wishes.clone()), []);
    compositor.act(|state| state.point(20.0, 10.0));
    for (edge, expected) in [
        (ResizeEdge::NorthWest, Edge::TopLeft),
        (ResizeEdge::North, Edge::Top),
        (ResizeEdge::NorthEast, Edge::TopRight),
        (ResizeEdge::East, Edge::Right),
        (ResizeEdge::SouthEast, Edge::BottomRight),
        (ResizeEdge::South, Edge::Bottom),
        (ResizeEdge::SouthWest, Edge::BottomLeft),
        (ResizeEdge::West, Edge::Left),
    ] {
        let press = compositor.act(|state| state.button(LEFT_BUTTON, ButtonState::Pressed));
        window.events_until("the press", |event| is_button(event, true));
        window.order(move |_, window| window.begin_resize(edge));
        // The compositor does not say when the button goes up.
        window.events_until("the release", |event| is_button(event, false));
        assert_eq!(take_wishes(&compositor, 1), [Wish::Resize(press, expected)]);
    }
    let press = compositor.act(|state| state.button(LEFT_BUTTON, ButtonState::Pressed));
    window.events_until("the press", |event| is_button(event, true));
    window.order(|_, window| window.begin_move());
    window.events_until("the release", |event| is_button(event, false));
    assert_eq!(take_wishes(&compositor, 1), [Wish::Move(press)]);
    // Leaving the window does not release the button once more.
    compositor.act(State::stop_pointing);
    let events = window.events_until("the end", |event| *event == egui::Event::PointerGone);
    assert!(
        !events.iter().any(|event| is_button(event, false)),
        "{events:?}",
    );
    window.close();
}

fn is_button(event: &egui::Event, is_pressed: bool) -> bool {
    matches!(event, egui::Event::PointerButton { pressed, .. } if *pressed == is_pressed)
}

#[test]
fn the_window_menu_opens_where_the_compositor_has_one() {
    let compositor = Compositor::start(Behaviour {
        scale: 180,
        ..Behaviour::default()
    });
    let window = open(&compositor);
    window.wait_for("a menu", |report| report.state.has_window_menu);
    let press = compositor.act(|state| {
        state.point(20.0, 10.0);
        state.button(0x111, ButtonState::Pressed)
    });
    window.events_until("the press", |event| is_button(event, true));
    window.order(|_, window| window.show_window_menu(pos2(20.0, 10.0)));
    assert_eq!(take_wishes(&compositor, 1), [Wish::Menu(press, (20, 10))]);
    compositor.act(|state| {
        let maximize = u32::from(WmCapabilities::Maximize).to_ne_bytes().to_vec();
        state
            .window()
            .toplevel
            .as_ref()
            .unwrap()
            .wm_capabilities(maximize);
        state.configure((400, 300), &[]);
    });
    window.wait_for("no menu", |report| !report.state.has_window_menu);
    window.order(|_, window| window.show_window_menu(pos2(20.0, 10.0)));
    window.settle();
    assert_eq!(compositor.act(|state| state.window().wishes.clone()), []);
    window.close();
}

#[test]
fn an_app_decides_whether_its_window_closes() {
    let compositor = start();
    let ask_to_close = |state: &mut State| state.window().toplevel.as_ref().unwrap().close();
    let refusing = Beginning {
        refuses_to_close: true,
        ..Beginning::default()
    };
    let window = open_with(&compositor, compositor.options("Stays"), refusing);
    compositor.act(ask_to_close);
    window.settle();
    window.close();
    compositor.wait_for("end", |state| state.surfaces.is_empty().then_some(()));
    let window = open(&compositor);
    compositor.act(ask_to_close);
    window.closes_well();
}

#[test]
fn several_windows_live_on_threads_of_their_own() {
    let compositor = start();
    let windows = ["One", "Two", "Three"]
        .map(|title| TestWindow::start(compositor.options(title), Beginning::default()));
    compositor.wait_for("three pictures", |state| {
        let shown = state
            .surfaces
            .iter()
            .filter(|window| window.shown.count > 0);
        (shown.count() == 3).then_some(())
    });
    windows.into_iter().for_each(TestWindow::close);
}

/// Without a keyboard, the window that looks active has the focus.
#[test]
fn a_window_without_a_keyboard_follows_its_state() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| state.devices.unplug());
    window.wait_for("no focus", |report| !report.state.is_focused);
    compositor.act(|state| state.configure((400, 300), &[ToplevelState::Activated]));
    window.wait_for("the focus", |report| report.state.is_focused);
    window.close();
}
