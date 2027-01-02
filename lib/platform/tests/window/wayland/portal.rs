//! What a window takes from the desktop portal and tells it. The tests play the session bus.

use super::{
    compositor::{Behaviour, Compositor, desktop::EXPORTED},
    open_with, start,
};
use crate::{
    observer::eventually,
    probe::{Beginning, PATIENCE},
};
use egui::OpenUrl;
use gitgrs_platform::{Environment, PointerTheme, ThemePreference, WindowOptions};
use std::{
    fs::{create_dir_all, write},
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
};
use tempfile::{TempDir, tempdir};

/// A session bus that the portal is on.
struct Bus {
    directory: TempDir,
    listener: UnixListener,
}

/// The bus as one connection of the window sees it.
struct Client {
    stream: BufReader<UnixStream>,
    /// How many calls there were, which is the number of the last one.
    calls: u32,
}

/// Bytes in the form of <https://dbus.freedesktop.org/doc/dbus-specification.html>.
#[derive(Default)]
struct Encoder(Vec<u8>);

impl Encoder {
    fn align(&mut self, boundary: usize) {
        let Self(bytes) = self;
        bytes.resize(bytes.len().next_multiple_of(boundary), 0);
    }

    fn number(&mut self, number: u32) {
        self.align(4);
        self.0.extend(number.to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.number(length(text.as_bytes()));
        self.0.extend(text.as_bytes());
        self.0.push(0);
    }

    fn signature(&mut self, signature: &str) {
        self.0.push(u8::try_from(signature.len()).unwrap());
        self.0.extend(signature.as_bytes());
        self.0.push(0);
    }

    /// An array of structures or of entries of a dictionary.
    fn array(&mut self, write: impl FnOnce(&mut Self)) {
        self.number(0);
        let after_length = self.0.len();
        self.align(8);
        let start = self.0.len();
        write(self);
        let length = length(&self.0[start..]).to_le_bytes();
        let place = self.0[..after_length].iter_mut().rev();
        place
            .zip(length.into_iter().rev())
            .for_each(|(byte, part)| *byte = part);
    }

    /// A namespace of the portal that holds one setting.
    fn setting(&mut self, namespace: &str, key: &str, kind: &str, number: u32) {
        self.align(8);
        self.text(namespace);
        self.array(|settings| {
            settings.text(key);
            settings.signature(kind);
            settings.number(number);
        });
    }
}

fn length(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap()
}

impl Bus {
    fn start() -> Self {
        let directory = tempdir().unwrap();
        let listener = UnixListener::bind(directory.path().join("bus")).unwrap();
        listener.set_nonblocking(true).unwrap();
        Self {
            directory,
            listener,
        }
    }

    /// Let a window know of the bus.
    fn join(&self, options: WindowOptions) -> WindowOptions {
        let socket = self.directory.path().join("bus");
        WindowOptions {
            environment: Environment {
                session_bus: Some(format!("unix:path={}", socket.display())),
                ..options.environment
            },
            ..options
        }
    }

    /// Take a connection, and go through what each one begins with.
    fn accept(&self) -> Client {
        let (stream, _) = eventually("a connection to the bus", || self.listener.accept().ok());
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut client = Client {
            stream: BufReader::new(stream),
            calls: 0,
        };
        for (expected, answer) in [
            ("\0AUTH EXTERNAL ", "OK 0123\r\n"),
            ("NEGOTIATE_UNIX_FD", "AGREE_UNIX_FD\r\n"),
            ("BEGIN", ""),
        ] {
            let mut line = String::new();
            client.stream.read_line(&mut line).unwrap();
            assert!(line.starts_with(expected), "{line}");
            client.send(answer.as_bytes());
        }
        client.take_call("Hello");
        let mut name = Encoder::default();
        name.text(":1.5");
        client.answer("s", &name);
        client
    }
}

impl Client {
    fn send(&mut self, bytes: &[u8]) {
        self.stream.get_mut().write_all(bytes).unwrap();
    }

    /// Wait for a call of this method, and return its bytes.
    fn take_call(&mut self, method: &str) -> Vec<u8> {
        let mut message = vec![0; 16];
        self.stream.read_exact(&mut message).unwrap();
        let (lengths, _) = message.as_chunks();
        let [_, body, _, fields] = [0, 1, 2, 3].map(|index| u32::from_le_bytes(lengths[index]));
        let rest = fields.next_multiple_of(8) + body;
        message.resize(16 + usize::try_from(rest).unwrap(), 0);
        self.stream.read_exact(&mut message[16..]).unwrap();
        assert!(contains(&message, method), "{}", message.escape_ascii());
        self.calls += 1;
        message
    }

    /// Answer the last call.
    fn answer(&mut self, signature: &str, body: &Encoder) {
        let mut message = Encoder(vec![b'l', 2, 1, 1]);
        message.number(length(&body.0));
        message.number(1);
        message.array(|fields| {
            fields.0.push(5);
            fields.signature("u");
            fields.number(self.calls);
            fields.align(8);
            fields.0.push(7);
            fields.signature("s");
            fields.text(":1.7");
            fields.align(8);
            fields.0.push(8);
            fields.signature("g");
            fields.signature(signature);
        });
        message.align(8);
        message.0.extend(&body.0);
        self.send(&message.0);
    }
}

fn contains(message: &[u8], text: &str) -> bool {
    String::from_utf8_lossy(message).contains(text)
}

/// Write a theme whose arrow is one pixel for each height, and return its directory. The
/// bytes of a pixel tell the heights apart.
fn write_theme(directory: &Path, pictures: [(u32, u8); 2]) -> PathBuf {
    const KIND: u32 = 0xfffd_0002;
    let (mut contents, mut chunks) = (vec![16, 0x1_0000, 2], Vec::new());
    for ((height, byte), start) in pictures.into_iter().zip([40, 80]) {
        contents.extend([KIND, height, start]);
        let pixel = u32::from_le_bytes([byte; 4]);
        chunks.extend([36, KIND, height, 1, 1, 1, 0, 0, 0, pixel]);
    }
    let numbers = contents.into_iter().chain(chunks);
    let file = b"Xcur".iter().copied();
    let file: Vec<_> = file.chain(numbers.flat_map(u32::to_le_bytes)).collect();
    let cursors = directory.join("cursors");
    create_dir_all(&cursors).unwrap();
    write(cursors.join("default"), file).unwrap();
    directory.to_owned()
}

fn wait_for_arrow(compositor: &Compositor, expected: u8) {
    compositor.wait_for(&format!("arrow {expected}"), |state| {
        let (_, surface, _) = state.devices.drawn_cursor.clone()?;
        let pixels = &state.surface_of(&surface).shown.pixels;
        (*pixels == [[expected; 3]]).then_some(())
    });
}

#[test]
fn a_window_follows_the_settings_of_the_portal() {
    let compositor = Compositor::start(Behaviour {
        missing: vec!["wp_cursor_shape_manager_v1"],
        ..Behaviour::default()
    });
    let directory = tempdir().unwrap();
    let theme = write_theme(directory.path(), [(24, 1), (36, 2)]);
    let bus = Bus::start();
    let mut options = bus.join(compositor.options("Settings"));
    options.environment.pointer_theme = PointerTheme {
        name: Some(theme.to_str().unwrap().to_owned()),
        size: None,
    };
    let window = open_with(&compositor, options, Beginning::default());
    window.without_field();
    compositor.act(|state| state.point(30.0, 40.0));
    wait_for_arrow(&compositor, 1);

    let mut portal = bus.accept();
    for _ in 0..2 {
        portal.take_call("AddMatch");
        portal.answer("", &Encoder::default());
    }
    portal.take_call("ReadAll");
    let mut settings = Encoder::default();
    settings.array(|namespaces| {
        namespaces.setting("org.freedesktop.appearance", "color-scheme", "u", 1);
        namespaces.setting("org.gnome.desktop.interface", "cursor-size", "i", 36);
    });
    portal.answer("a{sa{sv}}", &settings);
    window.wait_for("a dark theme", |report| {
        report.state.theme == ThemePreference::Dark
    });
    wait_for_arrow(&compositor, 2);
    window.close();
}

/// The dialog in which the user chooses a program is in front of the window then.
#[test]
fn a_question_of_the_portal_belongs_to_the_window() {
    let compositor = start();
    let bus = Bus::start();
    let options = bus.join(compositor.options("Link"));
    let window = open_with(&compositor, options, Beginning::default());
    // The first connection asks for the settings, which this desktop does not have.
    drop(bus.accept());
    window.order(|ui, _| {
        let link = OpenUrl::new_tab("https://example.org/");
        ui.ctx().open_url(link);
    });
    let mut portal = bus.accept();
    portal.take_call("AddMatch");
    portal.answer("", &Encoder::default());
    let call = portal.take_call("OpenURI");
    assert!(contains(&call, "https://example.org/"));
    let name = format!("wayland:{EXPORTED}\0");
    assert!(contains(&call, &name), "{}", call.escape_ascii());
    window.close();
}
