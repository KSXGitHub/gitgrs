//! A Wayland compositor in this process, which shows nothing and keeps what it is told.
//!
//! It composes the areas that a window calls damaged and no others, and notes as a fault what
//! a real compositor would end the connection for.

pub(super) mod desktop;
pub(super) mod globals;
pub(super) mod memory;
pub(super) mod seat;
pub(super) mod selection;
pub(super) mod surface;
pub(super) mod text_input;

use crate::observer::eventually;
use desktop::Desktop;
use gitgrs_platform::{Environment, WindowOptions};
use memory::Attached;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::ioctl_fionread,
};
use seat::Devices;
use selection::Selections;
use std::{
    net::Shutdown,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use surface::TestSurface;
use tempfile::{TempDir, tempdir};
use text_input::InputMethod;
use wayland_protocols::xdg::shell::server::xdg_wm_base::XdgWmBase;
use wayland_server::{
    Display, DisplayHandle, ListeningSocket,
    backend::{ClientData, ClientId, DisconnectReason},
};

/// What the compositor can do and does by itself.
#[derive(Clone, Debug)]
pub(super) struct Behaviour {
    /// Interfaces that it does not offer.
    pub(super) missing: Vec<&'static str>,
    /// The scale of its monitor, in parts of 120.
    pub(super) scale: u32,
    /// Whether it gives a picture back once there is another one.
    pub(super) releases: bool,
    /// Whether it says when a picture was shown.
    pub(super) shows: bool,
    /// Whether it stops for a while once a window has begun to talk to it.
    pub(super) falls_silent: bool,
    /// Whether it names a size when a window asks for one.
    pub(super) configures: bool,
    /// The room on its monitor.
    pub(super) bounds: (i32, i32),
    /// How often its monitor shows a new picture, in thousandths of a hertz.
    pub(super) refresh_rate: i32,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            missing: Vec::new(),
            scale: 120,
            releases: true,
            shows: true,
            falls_silent: false,
            configures: true,
            bounds: (1366, 960),
            refresh_rate: 120_000,
        }
    }
}

/// The connections of the windows.
#[derive(Default)]
pub(super) struct Connections {
    /// What they go through, to end them.
    streams: Vec<UnixStream>,
    /// The object that asks the last window whether it is alive.
    pub(super) shell: Option<XdgWmBase>,
    /// The numbers of the questions that were answered.
    pub(super) answered: Vec<u32>,
}

/// What the compositor knows.
pub(super) struct State {
    pub(super) handle: DisplayHandle,
    pub(super) behaviour: Behaviour,
    pub(super) surfaces: Vec<TestSurface>,
    pub(super) devices: Devices,
    pub(super) selections: Selections,
    pub(super) input_method: InputMethod,
    pub(super) desktop: Desktop,
    pub(super) connections: Connections,
    serial: u32,
    /// What no window may do.
    faults: Vec<String>,
}

impl State {
    pub(super) fn next_serial(&mut self) -> u32 {
        self.serial += 1;
        self.serial
    }

    fn fault(&mut self, what: impl Into<String>) {
        self.faults.push(what.into());
    }

    /// How much the window of a test that has one has sent that was not read yet.
    pub(super) fn unread_bytes(&self) -> u64 {
        ioctl_fionread(&self.connections.streams[0]).unwrap()
    }

    /// The window of a test that has one.
    pub(super) fn window(&mut self) -> &mut TestSurface {
        let mut windows = self.surfaces.iter_mut();
        windows.find(|surface| surface.toplevel.is_some()).unwrap()
    }

    /// Give a picture back, which the window must not have changed meanwhile.
    fn release(&mut self, attached: Attached) {
        if !attached.is_unchanged() {
            self.fault("a picture was changed before it was released");
        }
        attached.buffer.release();
    }
}

pub(super) struct Compositor {
    directory: TempDir,
    state: Arc<Mutex<State>>,
    is_over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct NoData;

impl ClientData for NoData {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

impl Compositor {
    pub(super) fn start(behaviour: Behaviour) -> Self {
        let directory = tempdir().unwrap();
        let socket = ListeningSocket::bind_absolute(directory.path().join("socket")).unwrap();
        let display = Display::new().unwrap();
        let handle = display.handle();
        let mut state = State {
            handle,
            behaviour,
            surfaces: Vec::new(),
            devices: Devices::default(),
            selections: Selections::default(),
            input_method: InputMethod::default(),
            desktop: Desktop::default(),
            connections: Connections::default(),
            serial: 0,
            faults: Vec::new(),
        };
        state.offer_globals();
        let state = Arc::new(Mutex::new(state));
        let is_over = Arc::new(AtomicBool::new(false));
        let (shared, over) = (Arc::clone(&state), Arc::clone(&is_over));
        let thread = thread::Builder::new()
            .name("compositor".to_owned())
            .spawn(move || serve(display, &socket, &shared, &over))
            .unwrap();
        Self {
            directory,
            state,
            is_over,
            thread: Some(thread),
        }
    }

    pub(super) fn socket(&self) -> PathBuf {
        self.directory.path().join("socket")
    }

    /// What a window of this compositor is like unless the test says otherwise.
    pub(super) fn options(&self, title: &str) -> WindowOptions {
        WindowOptions {
            size: egui::vec2(400.0, 300.0),
            environment: Environment {
                wayland_socket: Some(self.socket()),
                ..Environment::default()
            },
            ..WindowOptions::new("gitgrs-test", title)
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Do something, and send the events that it brings.
    pub(super) fn act<Output>(&self, action: impl FnOnce(&mut State) -> Output) -> Output {
        let mut state = self.lock();
        let output = action(&mut state);
        let mut handle = state.handle.clone();
        drop(state);
        // A window that is gone cannot be told.
        let _ = handle.flush_clients();
        output
    }

    /// Wait until something has happened.
    pub(super) fn wait_for<Output>(
        &self,
        what: &str,
        look: impl Fn(&mut State) -> Option<Output>,
    ) -> Output {
        eventually(what, || self.act(&look))
    }

    /// End every connection, as a compositor that crashes does.
    pub(super) fn crash(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        if thread::panicking() {
            return;
        }
        self.crash();
        let faults = &self.lock().faults;
        assert!(faults.is_empty(), "{faults:?}");
    }
}

fn serve(
    mut display: Display<State>,
    socket: &ListeningSocket,
    state: &Mutex<State>,
    is_over: &AtomicBool,
) {
    let pause = Timespec::try_from(Duration::from_millis(10)).unwrap();
    while !is_over.load(Ordering::Relaxed) {
        let backend = display.backend().poll_fd().try_clone_to_owned().unwrap();
        let mut sources = [
            PollFd::new(&backend, PollFlags::IN),
            PollFd::new(socket, PollFlags::IN),
        ];
        // The test sees to it that this comes to an end.
        let _ = poll(&mut sources, Some(&pause));
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(stream) = socket.accept().unwrap() {
            state.connections.streams.push(stream.try_clone().unwrap());
            let data = Arc::new(NoData);
            display.handle().insert_client(stream, data).unwrap();
        }
        display.dispatch_clients(&mut state).unwrap();
        // A window that is gone cannot be told.
        let _ = display.flush_clients();
    }
    let state = state.lock().unwrap_or_else(PoisonError::into_inner);
    for stream in &state.connections.streams {
        // The window may have closed it already.
        let _ = stream.shutdown(Shutdown::Both);
    }
}
