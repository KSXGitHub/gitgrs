use super::{
    compositor::{Behaviour, Compositor, State},
    open, open_with, start,
};
use crate::{
    observer::Observer,
    probe::{Beginning, TestWindow},
};
use gitgrs_fixture::XServer;
use gitgrs_platform::{Environment, Patience, PlatformError, WindowOptions};
use pretty_assertions::assert_eq;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, bind, listen, socket};
use std::{
    os::unix::net::UnixStream,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};
use tempfile::tempdir;
use wayland_protocols::xdg::shell::server::xdg_wm_base;
use wayland_server::Resource;

fn error_of(options: WindowOptions) -> PlatformError {
    gitgrs_platform::run(options, |_, _| Ok::<Nothing, PlatformError>(Nothing)).unwrap_err()
}

/// An app that is never shown.
struct Nothing;

impl gitgrs_platform::App for Nothing {
    fn frame(&mut self, _: &mut egui::Ui, _: &mut gitgrs_platform::Window) {}
}

#[test]
fn a_compositor_that_lacks_what_a_window_needs_is_named() {
    for missing in ["wl_compositor", "wl_shm", "xdg_wm_base"] {
        let compositor = Compositor::start(Behaviour {
            missing: vec![missing],
            ..Behaviour::default()
        });
        let error = error_of(compositor.options("Missing"));
        assert!(error.to_string().contains(missing), "{error}");
    }
}

#[test]
fn a_window_does_without_what_it_can_do_without() {
    let compositor = Compositor::start(Behaviour {
        missing: vec![
            "wl_data_device_manager",
            "wl_output",
            "wl_seat",
            "wp_cursor_shape_manager_v1",
            "wp_fractional_scale_manager_v1",
            "wp_viewporter",
            "xdg_activation_v1",
            "xdg_toplevel_icon_manager_v1",
            "zwp_primary_selection_device_manager_v1",
            "zwp_text_input_manager_v3",
            "zxdg_decoration_manager_v1",
            "zxdg_exporter_v2",
        ],
        ..Behaviour::default()
    });
    let window = open_with(
        &compositor,
        compositor.options("Bare"),
        Beginning::default(),
    );
    window.handle.raise();
    window.settle();
    window.close();
}

#[test]
fn a_compositor_that_ends_is_an_error() {
    let mut compositor = start();
    let window = open(&compositor);
    window.settle();
    compositor.crash();
    let error = window.wait_for_end();
    assert!(
        matches!(error, Some(PlatformError::WaylandLost(_))),
        "{error:?}",
    );
}

/// Have the window send something until the compositor has no room for more. Nothing may
/// read it meanwhile.
fn send_until_full(window: &TestWindow, state: &State) -> String {
    for number in 0..2000 {
        let title = format!("{number} {}", "ử".repeat(400));
        let before = state.unread_bytes();
        let sent = title.clone();
        window.order(move |_, window| window.set_title(sent));
        window.wait_for("a frame", |_| true);
        let deadline = Instant::now() + Duration::from_millis(100);
        while state.unread_bytes() == before {
            if Instant::now() > deadline {
                return title;
            }
            sleep(Duration::from_millis(1));
        }
    }
    panic!("there is always room for more");
}

/// What the window wanted to send goes its way later.
#[test]
fn a_window_waits_for_a_compositor_that_stands_still() {
    let compositor = start();
    let window = open(&compositor);
    window.without_field();
    // The compositor reads nothing while the test has its state.
    let title = compositor.act(|state| send_until_full(&window, state));
    compositor.wait_for("the last title", |state| {
        (state.window().description.title == title).then_some(())
    });
    window.close();
}

/// A compositor offers to end a window that does not answer.
#[test]
fn a_window_says_that_it_is_alive() {
    let compositor = start();
    let window = open(&compositor);
    for number in [7, 8] {
        compositor.act(|state| state.connections.shell.as_ref().unwrap().ping(number));
        compositor.wait_for("answer", |state| {
            (state.connections.answered.last() == Some(&number)).then_some(())
        });
    }
    window.close();
}

#[test]
fn the_reason_of_a_protocol_error_is_told() {
    let compositor = start();
    let window = open(&compositor);
    compositor.act(|state| {
        let shell = state.window().shell.as_ref().unwrap();
        shell.post_error(xdg_wm_base::Error::Role, "the tests say so");
    });
    let error = window.wait_for_end().unwrap();
    assert!(error.to_string().contains("the tests say so"), "{error}");
}

fn unreachable_socket() -> Environment {
    Environment {
        wayland_socket: Some(PathBuf::from("/nowhere/wayland-0")),
        ..Environment::default()
    }
}

#[test]
fn a_socket_that_nobody_listens_on_is_named() {
    let error = error_of(WindowOptions {
        environment: unreachable_socket(),
        ..WindowOptions::new("gitgrs-test", "Nowhere")
    });
    assert!(error.to_string().contains("/nowhere/wayland-0"), "{error}");
}

/// The socket is there, and nobody takes the connection.
#[test]
fn a_compositor_that_does_not_answer_is_given_up() {
    let directory = tempdir().unwrap();
    for (name, waiting) in [("silent", 0), ("full", 1)] {
        let path = directory.path().join(name);
        let listener = socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap();
        bind(&listener, &SocketAddrUnix::new(&path).unwrap()).unwrap();
        // One connection may wait, and the next one is not even made.
        listen(&listener, 0).unwrap();
        let _waiting: Vec<_> = (0..waiting)
            .map(|_| UnixStream::connect(&path).unwrap())
            .collect();
        let options = WindowOptions {
            environment: Environment {
                wayland_socket: Some(path),
                ..Environment::default()
            },
            patience: Patience {
                compositor: Duration::from_millis(100),
                ..Patience::default()
            },
            ..WindowOptions::new("gitgrs-test", "Silence")
        };
        let error = error_of(options);
        assert!(
            matches!(error, PlatformError::WaylandSilent),
            "{name}: {error}",
        );
    }
}

#[test]
fn a_compositor_that_falls_silent_later_is_given_up() {
    let compositor = Compositor::start(Behaviour {
        falls_silent: true,
        ..Behaviour::default()
    });
    let error = error_of(WindowOptions {
        patience: Patience {
            compositor: Duration::from_millis(100),
            ..Patience::default()
        },
        ..compositor.options("Silence")
    });
    assert!(matches!(error, PlatformError::WaylandSilent), "{error}");
}

#[test]
fn without_any_display_both_are_named() {
    let error = error_of(WindowOptions {
        environment: Environment::default(),
        ..WindowOptions::new("gitgrs-test", "None")
    });
    let text = error.to_string();
    assert!(
        text.contains("WAYLAND_DISPLAY") && text.contains(" DISPLAY"),
        "{text}",
    );
}

/// A session with both, whose Wayland has gone wrong.
#[test]
fn a_user_who_prefers_wayland_gets_x11_where_wayland_fails() {
    let Some(server) = XServer::start() else {
        return;
    };
    let options = WindowOptions {
        environment: Environment {
            display: Some(server.display().to_owned()),
            prefers_wayland: true,
            ..unreachable_socket()
        },
        ..WindowOptions::new("gitgrs-test", "Fallback")
    };
    let window = TestWindow::start(options, Beginning::default());
    Observer::new(&server).wait_for_window("Fallback");
    window.close();
}

#[test]
fn the_preference_decides_where_there_are_both() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    for prefers_wayland in [false, true] {
        let compositor = start();
        let options = compositor.options("Both");
        let options = WindowOptions {
            environment: Environment {
                display: Some(server.display().to_owned()),
                prefers_wayland,
                ..options.environment
            },
            ..options
        };
        let window = TestWindow::start(options, Beginning::default());
        match prefers_wayland {
            true => {
                compositor.wait_for("window", |state| (!state.surfaces.is_empty()).then_some(()));
            }
            false => {
                observer.wait_for_window("Both");
            }
        }
        window.close();
        assert_eq!(compositor.act(|state| state.surfaces.len()), 0);
    }
}
