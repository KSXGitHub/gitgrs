use super::{
    check_picture,
    compositor::{Behaviour, Compositor, State},
    open, open_scene, show_step, start,
};
use crate::{
    presentation::draw_scene,
    probe::{Beginning, TestWindow},
};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;

/// The most pictures that a window has on their way at once.
const MOST_PICTURES: usize = 3;

#[test]
fn the_window_shows_what_was_painted() {
    let compositor = start();
    let window = open_scene(&compositor, compositor.options("Picture"));
    for number in 0..4 {
        show_step(&window, number);
        check_picture(&compositor, (400, 300), number, 1.0);
    }
    for (width, height) in [(801, 600), (333, 222), (400, 300)] {
        compositor.act(|state| state.configure((width.into(), height.into()), &[]));
        check_picture(&compositor, (width, height), 3, 1.0);
    }
    window.close();
}

/// A compositor ends the connection of a window that shows something before.
#[test]
fn a_window_shows_nothing_until_it_has_a_size() {
    let compositor = Compositor::start(Behaviour {
        configures: false,
        ..Behaviour::default()
    });
    let beginning = Beginning {
        scene: Some(draw_scene),
        ..Beginning::default()
    };
    let window = TestWindow::start(compositor.options("Early"), beginning);
    window.wait_for("the first frame", |_| true);
    compositor.wait_for("window", |state| {
        let mut surfaces = state.surfaces.iter();
        surfaces.any(|one| one.toplevel.is_some()).then_some(())
    });
    sleep(Duration::from_millis(100));
    assert_eq!(compositor.act(|state| state.window().shown.count), 0);
    compositor.act(|state| state.configure((333, 222), &[]));
    check_picture(&compositor, (333, 222), 0, 1.0);
    window.close();
}

#[test]
fn a_change_damages_the_area_that_it_is_in() {
    let compositor = start();
    let window = open_scene(&compositor, compositor.options("Picture"));
    check_picture(&compositor, (400, 300), 0, 1.0);
    window.settle();
    show_step(&window, 1);
    check_picture(&compositor, (400, 300), 1, 1.0);
    let damage = compositor.act(|state| state.window().shown.damage.clone());
    let pixels: i32 = damage
        .iter()
        .map(|[_, _, width, height]| width * height)
        .sum();
    assert!((1..400 * 300 / 2).contains(&pixels), "{damage:?}");
    window.close();
}

/// A picture that the compositor still reads must not change, which the compositor of the
/// tests checks when it gives the picture back.
#[test]
fn a_window_waits_for_a_compositor_that_keeps_its_pictures() {
    let compositor = Compositor::start(Behaviour {
        releases: false,
        ..Behaviour::default()
    });
    let window = open_scene(&compositor, compositor.options("Kept"));
    for number in 1..=8 {
        show_step(&window, number);
        sleep(Duration::from_millis(30));
    }
    let kept = compositor.act(|state| state.window().attached.len());
    assert_eq!(kept, MOST_PICTURES);
    // A frame that could not be shown is not drawn either.
    window.take_reports(drop);
    window.order(|ui, _| ui.ctx().request_repaint());
    let count = count_frames(&window);
    assert!(count <= 1, "{count}");
    // A hidden window still draws now and then, and does not take more memory for that.
    compositor.act(|state| state.configure((400, 300), &[ToplevelState::Suspended]));
    window.wait_for("a frame while it is hidden", |_| true);
    window.settle();
    let kept = compositor.act(|state| state.window().attached.len());
    assert_eq!(kept, MOST_PICTURES);
    compositor.act(|state| state.configure((400, 300), &[]));
    compositor.act(State::release_all);
    check_picture(&compositor, (400, 300), 8, 1.0);
    window.close();
}

/// How many frames an app that always wants the next one gets in a while.
pub(super) fn count_frames(window: &TestWindow) -> usize {
    let end = Instant::now() + Duration::from_millis(400);
    let mut count = 0;
    while window.has_frame_within(end.saturating_duration_since(Instant::now())) {
        window.order(|ui, _| ui.ctx().request_repaint());
        count += 1;
    }
    count
}

#[test]
fn a_suspended_window_hardly_draws() {
    let compositor = start();
    let window = open(&compositor);
    window.order(|ui, _| ui.ctx().request_repaint());
    assert!(count_frames(&window) > 5);
    compositor.act(|state| state.configure((400, 300), &[ToplevelState::Suspended]));
    // A frame may be on its way.
    count_frames(&window);
    assert!(count_frames(&window) <= 1);
    compositor.act(|state| state.configure((400, 300), &[]));
    count_frames(&window);
    assert!(count_frames(&window) > 5);
    window.close();
}

/// The next frame begins once the compositor has shown the last one, which a slow monitor
/// takes its time for.
#[test]
fn a_window_draws_no_faster_than_the_compositor_shows() {
    let compositor = start();
    let window = open_scene(&compositor, compositor.options("Slow"));
    window.settle();
    compositor.act(|state| state.behaviour.shows = false);
    show_step(&window, 1);
    check_picture(&compositor, (400, 300), 1, 1.0);
    window.order(|ui, _| ui.ctx().request_repaint());
    let count = count_frames(&window);
    assert!(count <= 2, "{count}");
    compositor.act(|state| {
        state.behaviour.shows = true;
        state.show_late();
    });
    window.order(|ui, _| ui.ctx().request_repaint());
    assert!(count_frames(&window) > 5);
    window.close();
}

/// Older compositors only stop asking for pictures.
#[test]
fn a_window_that_is_not_shown_goes_on_but_seldom() {
    let compositor = Compositor::start(Behaviour {
        shows: false,
        ..Behaviour::default()
    });
    let window = open_scene(&compositor, compositor.options("Hidden"));
    window.settle();
    show_step(&window, 1);
    check_picture(&compositor, (400, 300), 1, 1.0);
    window.order(|ui, _| ui.ctx().request_repaint());
    count_frames(&window);
    assert!(count_frames(&window) <= 1);
    compositor.act(|state| {
        state.behaviour.shows = true;
        state.show_late();
    });
    count_frames(&window);
    window.order(|ui, _| ui.ctx().request_repaint());
    assert!(count_frames(&window) > 5);
    window.close();
}

/// An app that draws nothing new costs nothing.
#[test]
fn a_window_at_rest_draws_nothing() {
    let compositor = start();
    let window = open_scene(&compositor, compositor.options("Rest"));
    window.settle();
    let count = compositor.act(|state| state.window().shown.count);
    // Longer than it takes to call a window hidden.
    assert!(!window.has_frame_within(Duration::from_millis(1300)));
    assert_eq!(compositor.act(|state| state.window().shown.count), count);
    window.close();
}

#[test]
fn a_window_that_becomes_too_large_is_drawn_again_once_it_is_smaller() {
    let compositor = start();
    let window = open_scene(&compositor, compositor.options("Large"));
    compositor.act(|state| state.configure((i32::MAX, i32::MAX), &[]));
    window.wait_for("the longest sides", |report| {
        report.state.size == egui::vec2(32_767.0, 32_767.0)
    });
    compositor.act(|state| state.configure((333, 222), &[]));
    check_picture(&compositor, (333, 222), 0, 1.0);
    window.close();
}
