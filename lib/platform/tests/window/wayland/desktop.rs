use super::{
    compositor::{Compositor, State, desktop::TokenRequest, memory::Picture, seat::KEY_A},
    open, open_with, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::{Color32, ColorImage};
use gitgrs_platform::{Environment, WindowOptions};
use pretty_assertions::assert_eq;
use wayland_server::{
    Resource,
    protocol::{wl_keyboard::KeyState, wl_surface::WlSurface},
};

fn wait_for_activation(compositor: &Compositor) -> (String, WlSurface) {
    compositor.wait_for("activation", |state| state.desktop.activated.pop())
}

#[test]
fn a_window_raises_itself_with_what_the_user_did_last() {
    let compositor = start();
    let window = open(&compositor);
    let serial = compositor.act(|state| state.key(KEY_A, KeyState::Pressed));
    window.wait_for("the key", |report| report.text == "a");
    window.handle.raise();
    let (token, surface) = wait_for_activation(&compositor);
    assert_eq!(token, "token 1");
    compositor.act(|state| {
        let request = TokenRequest {
            serial: Some(serial),
            surface: Some(surface.clone()),
        };
        assert_eq!(state.desktop.token_requests, [request]);
        assert_eq!(state.window().surface, surface);
    });
    window.close();
}

/// A compositor ignores a window that comes to the front by itself.
#[test]
fn the_window_with_the_focus_helps_another_one() {
    let compositor = start();
    let focused = open(&compositor);
    let serial = compositor.act(|state| state.key(KEY_A, KeyState::Pressed));
    focused.wait_for("the key", |report| report.text == "a");
    let behind = TestWindow::start(compositor.options("Behind"), Beginning::default());
    let [front, back] = compositor.wait_for("second picture", |state| {
        let shown = state.surfaces.iter().filter(|one| one.shown.count > 0);
        let surfaces: Vec<_> = shown.map(|one| one.surface.clone()).collect();
        <[WlSurface; 2]>::try_from(surfaces).ok()
    });
    behind.handle.raise();
    let (token, surface) = wait_for_activation(&compositor);
    assert_eq!((token.as_str(), surface), ("token 1", back.clone()));
    let request = TokenRequest {
        serial: Some(serial),
        surface: Some(front),
    };
    let take_requests = |state: &mut State| std::mem::take(&mut state.desktop.token_requests);
    assert_eq!(compositor.act(take_requests), [request]);
    // Once that window is gone, the other one has to ask by itself.
    focused.close();
    behind.handle.raise();
    let (_, surface) = wait_for_activation(&compositor);
    assert_eq!(surface, back);
    let request = TokenRequest {
        serial: None,
        surface: Some(back),
    };
    assert_eq!(compositor.act(take_requests), [request]);
    behind.close();
}

#[test]
fn a_window_passes_on_the_token_that_the_program_was_started_with() {
    let compositor = start();
    let options = compositor.options("Started");
    let options = WindowOptions {
        environment: Environment {
            activation_token: Some("from the launcher".to_owned()),
            ..options.environment
        },
        ..options
    };
    let window = open_with(&compositor, options, Beginning::default());
    let (token, _) = wait_for_activation(&compositor);
    assert_eq!(token, "from the launcher");
    window.settle();
    assert!(
        compositor.act(|state| state.desktop.activated.is_empty()),
        "once",
    );
    window.close();
}

#[test]
fn a_window_has_its_icon_in_every_size() {
    let compositor = start();
    let red = Color32::from_rgb(255, 0, 0);
    let options = WindowOptions {
        icons: [16, 32]
            .map(|side| ColorImage::filled([side; 2], red))
            .into(),
        ..compositor.options("Icon")
    };
    let window = TestWindow::start(options, Beginning::default());
    let icon = compositor.wait_for("icon", |state: &mut State| {
        let icon = state.desktop.shown_icon.clone();
        (!icon.is_empty()).then_some(icon)
    });
    for (picture, side) in icon.iter().zip([16, 32]) {
        let picture = picture.data::<Picture>().unwrap();
        assert_eq!((picture.width, picture.height), (side, side));
        assert_eq!(picture.pixels(), vec![[0, 0, 255]; side * side]);
    }
    assert_eq!(icon.len(), 2);
    window.close();
}

/// The token of any other window is worth nothing.
#[test]
fn the_window_that_had_the_focus_last_is_the_one_that_helps() {
    let compositor = start();
    let first = open(&compositor);
    let second = TestWindow::start(compositor.options("Second"), Beginning::default());
    let surface = compositor.wait_for("second picture", |state| {
        let mut shown = state.surfaces.iter().filter(|one| one.shown.count > 0);
        shown.nth(1).map(|one| one.surface.clone())
    });
    let serial = compositor.act(|state| {
        let serial = state.next_serial();
        // The keyboard of the window that came last.
        let keyboard = state.devices.keyboard.as_ref().unwrap();
        keyboard.enter(serial, &surface, Vec::new());
        state.key(KEY_A, KeyState::Pressed)
    });
    second.wait_for("the key", |report| report.text == "a");
    let behind = TestWindow::start(compositor.options("Behind"), Beginning::default());
    compositor.wait_for("third picture", |state| {
        let shown = state.surfaces.iter().filter(|one| one.shown.count > 0);
        (shown.count() == 3).then_some(())
    });
    behind.handle.raise();
    wait_for_activation(&compositor);
    let request = TokenRequest {
        serial: Some(serial),
        surface: Some(surface),
    };
    assert_eq!(
        compositor.act(|state| state.desktop.token_requests.clone()),
        [request],
    );
    for window in [behind, second, first] {
        window.close();
    }
}
