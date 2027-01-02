use super::{
    compositor::{
        Compositor, State,
        desktop::{EXPORTED, TokenRequest},
        memory::Picture,
        seat::KEY_A,
    },
    open, open_with, start,
};
use crate::probe::{Beginning, PATIENCE, TestWindow};
use egui::{Color32, ColorImage, OpenUrl};
use gitgrs_platform::{Environment, WindowOptions};
use pretty_assertions::assert_eq;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    sync::mpsc::channel,
    thread,
};
use tempfile::tempdir;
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

/// Answer everything that a connection to the session bus asks, with the same text. Returns
/// once a message has `wanted` in it.
fn serve_until(mut stream: UnixStream, wanted: &[u8]) -> io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?);
    loop {
        let mut line = String::new();
        lines.read_line(&mut line)?;
        match line.trim_start_matches('\0').split(' ').next() {
            Some("AUTH") => stream.write_all(b"OK 0123\r\n")?,
            Some("NEGOTIATE_UNIX_FD\r\n") => stream.write_all(b"AGREE_UNIX_FD\r\n")?,
            Some("BEGIN\r\n") => break,
            line => return Err(io::Error::other(format!("{line:?}"))),
        }
    }
    loop {
        // The length of the body, the serial and the length of the fields are at the start.
        let mut start = [0; 16];
        lines.read_exact(&mut start)?;
        let (numbers, _) = start.as_chunks::<4>();
        let [_, body, serial, fields] = [0, 1, 2, 3].map(|at| u32::from_le_bytes(numbers[at]));
        let length = fields.next_multiple_of(8) + body;
        let mut message = vec![0; length as usize];
        lines.read_exact(&mut message)?;
        if (0..message.len()).any(|at| message[at..].starts_with(wanted)) {
            return Ok(());
        }
        // A reply to the serial with one text, `:1.5`.
        let mut reply = b"l\x02\x01\x01\x09\0\0\0\x01\0\0\0\x0f\0\0\0\x05\x01u\0".to_vec();
        reply.extend(serial.to_le_bytes());
        reply.extend(b"\x08\x01g\0\x01s\0\0\x04\0\0\0:1.5\0");
        stream.write_all(&reply)?;
    }
}

/// The portal shows its questions in front of the window that has this name.
#[test]
fn the_portal_is_told_which_window_asks() {
    let compositor = start();
    let directory = tempdir().unwrap();
    let socket = directory.path().join("bus");
    let bus = UnixListener::bind(&socket).unwrap();
    let options = compositor.options("Portal");
    let options = WindowOptions {
        environment: Environment {
            session_bus: Some(format!("unix:path={}", socket.display())),
            ..options.environment
        },
        ..options
    };
    let (sender, found) = channel();
    let serve = move |stream: io::Result<UnixStream>| {
        let sender = sender.clone();
        let talk = move || {
            let name = format!("wayland:{EXPORTED}");
            let is_told = serve_until(stream.unwrap(), name.as_bytes()).is_ok();
            // The test may be over.
            let _ = is_told.then(|| sender.send(()));
        };
        thread::Builder::new().spawn(talk).unwrap();
    };
    let listen = move || bus.incoming().for_each(serve);
    thread::Builder::new().spawn(listen).unwrap();
    let window = open_with(&compositor, options, Beginning::default());
    window.order(|ui, _| ui.open_url(OpenUrl::new_tab("https://example.org/")));
    found.recv_timeout(PATIENCE).unwrap();
    window.close();
}
