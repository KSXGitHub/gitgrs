//! A window on a Wayland compositor.

use crate::{
    appearance::{Appearance, OtherSettings, PortalSettings},
    clipboard::{Paste, Pasted, Selection},
    error::PlatformError,
    handle::WindowHandle,
    options::WindowOptions,
    pointer_theme::PointerTheme,
    scale::Scale,
    window::ResizeEdge,
    window_system::{
        HANDOVER_PATIENCE, InputEvent, TextField, WindowEvent, WindowSystem, time_until,
    },
};
use activation::Beneficiary;
use buffers::Buffers;
use clipboard::Clipboard;
use egui::{CursorIcon, Pos2, Vec2};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use globals::Globals;
use keyboard::Keyboard;
use link::Link;
use outputs::{GlobalName, Outputs};
use pace::{FrameCallback, Pace};
use seat::Seat;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use surface::Surface;
use text_input::LogicalField;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::{Global, GlobalList, GlobalListContents},
    protocol::wl_registry::{self, WlRegistry},
};

mod activation;
mod buffers;
mod clipboard;
mod export;
mod fixed_picture;
mod globals;
mod icon;
mod keyboard;
mod link;
mod outputs;
mod pace;
mod pointer;
mod scale;
mod seat;
mod serial;
mod surface;
mod text_input;
mod touch;

pub(crate) struct WaylandWindow {
    link: Link,
    state: State,
    /// What the environment says about the pointer, which beats the desktop.
    theme_of_environment: PointerTheme,
}

/// What the events of the compositor change.
struct State {
    queue: QueueHandle<State>,
    globals: Globals,
    surface: Surface,
    buffers: Buffers,
    pace: Pace,
    outputs: Outputs,
    seat: Seat,
    clipboard: Clipboard,
    status: Status,
    /// What the event loop has not been told yet.
    events: VecDeque<WindowEvent>,
}

struct Status {
    /// What other threads and other windows reach this one by.
    handle: WindowHandle,
    /// Where the compositor is.
    socket: PathBuf,
    is_focused: bool,
    /// What the desktop portal calls the window. Empty if it has no name.
    portal_name: String,
    /// What lets the window come to the front once it has a picture.
    activation_token: Option<String>,
    pointer_theme: PointerTheme,
}

impl WaylandWindow {
    /// Create the window, which appears with its first picture.
    pub(crate) fn new(
        socket: &Path,
        options: &WindowOptions,
        handle: WindowHandle,
    ) -> Result<Self, PlatformError> {
        let (mut link, list) = Link::connect(socket, options.patience.compositor)?;
        let queue = link.queue().handle();
        let globals = Globals::bind(&list, &queue)?;
        let surface = Surface::new(&globals, options, &queue);
        let mut state = State {
            queue,
            globals,
            surface,
            buffers: Buffers::default(),
            pace: Pace::default(),
            outputs: Outputs::default(),
            seat: Seat::default(),
            clipboard: Clipboard::new(options.patience.clipboard),
            status: Status {
                handle,
                socket: socket.to_owned(),
                is_focused: false,
                portal_name: String::new(),
                activation_token: options.environment.activation_token.clone(),
                pointer_theme: options.environment.pointer_theme.clone(),
            },
            events: VecDeque::new(),
        };
        state.add_globals(&list);
        state.export();
        // Most compositors name the size right away, and the first picture has it then.
        link.round_trip(&mut state, options.patience.compositor)?;
        Ok(Self {
            link,
            state,
            theme_of_environment: options.environment.pointer_theme.clone(),
        })
    }
}

impl State {
    fn add_globals(&mut self, list: &GlobalList) {
        let registry = list.registry();
        for global in list.contents().clone_list() {
            self.add_global(registry, global);
        }
    }

    /// Take a monitor or the devices of a user.
    fn add_global(&mut self, registry: &WlRegistry, global: Global) {
        let Global {
            name,
            interface,
            version,
        } = global;
        let name = GlobalName(name);
        match interface.as_str() {
            "wl_output" => self.outputs.add(registry, name, version, &self.queue),
            "wl_seat" => self.add_seat(registry, name, version),
            _ => {}
        }
    }

    fn remove_global(
        &mut self,
        registry: &WlRegistry,
        name: GlobalName,
        others: &GlobalListContents,
    ) {
        self.outputs.remove(name);
        self.outputs_changed();
        if self.seat.is(name) {
            self.remove_seat();
            let others = others.clone_list().into_iter();
            others
                .filter(|global| global.interface == "wl_seat")
                .for_each(|seat| self.add_global(registry, seat));
        }
    }

    fn is_hidden(&self) -> bool {
        self.surface.states().is_suspended || self.pace.is_overdue()
    }

    /// Whether a picture can be shown now.
    ///
    /// A compositor asks for no more pictures of a window that nobody sees, and goes on
    /// without the one that fulfils its wishes only for so long.
    fn is_ready(&self) -> bool {
        let is_due = !self.pace.is_waiting() || self.surface.has_to_acknowledge();
        self.surface.is_configured() && (self.is_hidden() || is_due && self.buffers.has_free())
    }

    fn present(&mut self, canvas: &Canvas) {
        let has_size = canvas.size() == self.surface.pixel_size();
        if !has_size || !self.is_ready() {
            return;
        }
        if self.buffers.is_stale() || !self.buffers.has_shown() {
            let surface = self.surface.wl_surface();
            let memory = &self.globals.memory;
            if !self.buffers.attach(canvas, surface, memory, &self.queue) {
                return;
            }
        } else if !self.surface.has_to_acknowledge() {
            return;
        }
        if !self.pace.is_waiting() {
            self.surface.wl_surface().frame(&self.queue, FrameCallback);
            self.pace.handed_over(Instant::now());
        }
        self.surface.commit();
        if let Some(token) = self.status.activation_token.take() {
            self.activate(token);
        }
    }

    /// Queue what happens by itself when time passes.
    fn take_time(&mut self, now: Instant, link: &Link) {
        if self.pace.becomes_overdue(now) {
            self.events.push_back(WindowEvent::StateChanged);
        }
        let keyboard = self.seat.keyboard.as_mut();
        if let Some(key) = keyboard.and_then(|keyboard| keyboard.repeated(now, || link.ask())) {
            self.push_input(InputEvent::KeyPressed(key));
        }
    }

    /// The compositor keeps the release of a button that it was handed.
    fn pointer_taken(&mut self) {
        if let Some(pointer) = &mut self.seat.pointer {
            pointer.taken();
        }
        if let Some(touch) = &mut self.seat.touch {
            touch.taken();
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.forget_focus();
    }
}

impl WindowSystem for WaylandWindow {
    fn size(&self) -> PixelSize {
        self.state.surface.pixel_size()
    }

    fn scale(&self) -> Scale {
        self.state.surface.scale().scale()
    }

    fn is_maximized(&self) -> bool {
        self.state.surface.states().is_maximized
    }

    fn is_hidden(&self) -> bool {
        self.state.is_hidden()
    }

    fn has_window_menu(&self) -> bool {
        self.state.surface.has_window_menu()
    }

    /// A desktop with Wayland says everything through its portal.
    fn appearance(&self, portal: &PortalSettings) -> Appearance {
        Appearance::new(portal, OtherSettings::default())
    }

    fn follow_desktop(&mut self, portal: &PortalSettings) {
        let theme = self.theme_of_environment.or_desktop(portal);
        if let Some(pointer) = &mut self.state.seat.pointer {
            pointer.set_theme(theme.clone());
        }
        self.state.status.pointer_theme = theme;
    }

    fn portal_name(&self) -> String {
        self.state.status.portal_name.clone()
    }

    /// The window appears with its first picture.
    fn show(&mut self) -> Result<(), PlatformError> {
        Ok(())
    }

    /// A program that keeps what is copied may still be reading it.
    fn close(&mut self) -> Result<(), PlatformError> {
        self.state.surface.destroy();
        let goodbye = self.link.ask();
        let deadline = Instant::now().checked_add(HANDOVER_PATIENCE);
        while goodbye.is_alive() || self.state.clipboard.is_sending() {
            let Some(patience) = deadline.map(time_until).filter(|left| !left.is_zero()) else {
                break;
            };
            let transfers = self.state.clipboard.sources();
            self.link.wait(None, transfers, Some(patience))?;
            self.link.receive(&mut self.state)?;
            self.state.clipboard.advance();
        }
        Ok(())
    }

    fn next_event(&mut self) -> Result<Option<WindowEvent>, PlatformError> {
        if self.state.events.is_empty() {
            self.link.receive(&mut self.state)?;
            self.state.advance_transfers();
        }
        // A key that has gone up meanwhile does not repeat.
        if self.state.events.is_empty() {
            self.state.take_time(Instant::now(), &self.link);
        }
        Ok(self.state.events.pop_front())
    }

    fn wait(
        &mut self,
        news: &WindowHandle,
        timeout: Option<Duration>,
    ) -> Result<(), PlatformError> {
        let transfers = self.state.clipboard.sources();
        self.link.wait(Some(news), transfers, timeout)
    }

    fn deadline(&self) -> Option<Instant> {
        let keyboard = self.state.seat.keyboard.as_ref();
        let repeat = keyboard.and_then(Keyboard::deadline);
        let others = [self.state.pace.deadline(), self.state.clipboard.deadline()];
        repeat.into_iter().chain(others.into_iter().flatten()).min()
    }

    fn give_up_stalled(&mut self, now: Instant) -> Result<(), PlatformError> {
        self.state.clipboard.give_up_stalled(now);
        Ok(())
    }

    fn is_ready(&self) -> bool {
        self.state.is_ready()
    }

    fn mark_stale(&mut self, areas: Vec<PixelRect>) {
        self.state.buffers.mark_stale(&areas);
    }

    fn present(&mut self, canvas: &Canvas) -> Result<(), PlatformError> {
        self.state.present(canvas);
        Ok(())
    }

    /// Each picture acknowledges its size itself.
    fn acknowledge_resize(&mut self) -> Result<(), PlatformError> {
        Ok(())
    }

    fn set_title(&mut self, title: &str) -> Result<(), PlatformError> {
        self.state.surface.set_title(title);
        Ok(())
    }

    /// The compositor keeps the size of the window when it changes the scale.
    fn rescale(&mut self, _: Vec2, _: Scale) -> Result<(), PlatformError> {
        Ok(())
    }

    fn minimize(&mut self) -> Result<(), PlatformError> {
        self.state.surface.minimize();
        Ok(())
    }

    fn toggle_maximize(&mut self) -> Result<(), PlatformError> {
        self.state.surface.toggle_maximize();
        Ok(())
    }

    fn begin_move(&mut self) -> Result<bool, PlatformError> {
        let Some((seat, press)) = self.state.seat.drag() else {
            return Ok(false);
        };
        self.state.surface.begin_move(seat, press);
        self.state.pointer_taken();
        Ok(true)
    }

    fn begin_resize(&mut self, edge: ResizeEdge) -> Result<bool, PlatformError> {
        let Some((seat, press)) = self.state.seat.drag() else {
            return Ok(false);
        };
        self.state.surface.begin_resize(seat, press, edge);
        self.state.pointer_taken();
        Ok(true)
    }

    fn show_window_menu(&mut self, position: Pos2, scale: Scale) -> Result<bool, PlatformError> {
        let surface = &self.state.surface;
        let drag = self.state.seat.drag();
        let Some((seat, press)) = drag.filter(|_| surface.has_window_menu()) else {
            return Ok(false);
        };
        let position = surface.scale().logical_position(position, scale);
        surface.show_window_menu(seat, press, position);
        self.state.pointer_taken();
        Ok(true)
    }

    fn raise(&mut self) -> Result<(), PlatformError> {
        self.state.raise();
        Ok(())
    }

    fn lend_focus(&mut self, window: WindowHandle) {
        self.state.ask_for_token(Beneficiary::Other(window));
    }

    fn activate(&mut self, token: String) {
        self.state.activate(token);
    }

    fn show_cursor(&mut self, icon: CursorIcon) -> Result<(), PlatformError> {
        if let Some(pointer) = &mut self.state.seat.pointer {
            pointer.show_cursor(icon);
        }
        Ok(())
    }

    fn set_text_field(&mut self, field: Option<TextField>, scale: Scale) {
        let surface_scale = self.state.surface.scale();
        let field = field.map(|TextField { cursor, is_secret }| LogicalField {
            cursor: surface_scale.logical_rect(cursor, scale),
            is_secret,
        });
        if let Some(text_input) = &mut self.state.seat.text_input {
            text_input.set_field(field);
        }
    }

    fn interrupt_composition(&mut self) {
        if let Some(text_input) = &mut self.state.seat.text_input {
            text_input.interrupt();
        }
    }

    fn offer(&mut self, selection: Selection, text: String) -> Result<(), PlatformError> {
        let State {
            queue,
            globals,
            seat,
            clipboard,
            ..
        } = &mut self.state;
        clipboard.offer(
            selection,
            text,
            seat.last_input(),
            &globals.clipboards,
            queue,
        );
        Ok(())
    }

    fn ask(&mut self, paste: Paste) -> Result<Option<Pasted>, PlatformError> {
        Ok(self.state.clipboard.ask(paste))
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        globals: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => state.add_global(
                registry,
                Global {
                    name,
                    interface,
                    version,
                },
            ),
            wl_registry::Event::GlobalRemove { name } => {
                state.remove_global(registry, GlobalName(name), globals);
            }
            _ => {}
        }
    }
}
