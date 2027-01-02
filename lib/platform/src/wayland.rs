//! A window on a Wayland compositor.

use crate::{
    appearance::{Appearance, OtherSettings, PortalSettings},
    clipboard::{Paste, Pasted, Selection},
    error::PlatformError,
    handle::WindowHandle,
    options::WindowOptions,
    scale::Scale,
    window::ResizeEdge,
    window_system::{InputEvent, WindowEvent, WindowSystem},
};
use buffers::Buffers;
use egui::{CursorIcon, Pos2, Rect, Vec2};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use globals::Globals;
use keyboard::Keyboard;
use link::Link;
use outputs::{GlobalName, Outputs};
use pace::{FrameCallback, Pace};
use seat::Seat;
use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};
use surface::Surface;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{Global, GlobalList, GlobalListContents},
    protocol::wl_registry::{self, WlRegistry},
};

mod buffers;
mod globals;
mod keyboard;
mod link;
mod outputs;
mod pace;
mod pointer;
mod scale;
mod seat;
mod serial;
mod surface;

pub(crate) struct WaylandWindow {
    link: Link,
    state: State,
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
    is_focused: bool,
    /// What the event loop has not been told yet.
    events: VecDeque<WindowEvent>,
}

impl WaylandWindow {
    /// Create the window, which appears with its first picture.
    pub(crate) fn new(socket: &Path, options: &WindowOptions) -> Result<Self, PlatformError> {
        let (mut link, list) = Link::connect(socket)?;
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
            is_focused: false,
            events: VecDeque::new(),
        };
        state.add_globals(&list);
        // Most compositors name the size right away, and the first picture has it then.
        link.round_trip(&mut state)?;
        Ok(Self { link, state })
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
            "wl_seat" => self.seat.add(registry, name, version, &self.queue),
            _ => {}
        }
    }

    fn remove_global(&mut self, name: GlobalName) {
        self.outputs.remove(name);
        if self.seat.is(name) {
            self.remove_seat();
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
    }

    /// Queue what happens by itself when time passes.
    fn take_time(&mut self, now: Instant) {
        if self.pace.becomes_overdue(now) {
            self.events.push_back(WindowEvent::StateChanged);
        }
        let keyboard = self.seat.keyboard.as_mut();
        if let Some(key) = keyboard.and_then(|keyboard| keyboard.repeated(now)) {
            self.push_input(InputEvent::KeyPressed(key));
        }
    }

    /// The compositor keeps the release of a button that it was handed.
    fn pointer_taken(&mut self) {
        if let Some(pointer) = &mut self.seat.pointer {
            pointer.taken();
        }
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

    fn portal_name(&self) -> String {
        String::new()
    }

    /// The window appears with its first picture.
    fn show(&mut self) -> Result<(), PlatformError> {
        Ok(())
    }

    fn close(&mut self) -> Result<(), PlatformError> {
        self.state.surface.destroy();
        self.link.finish()
    }

    fn next_event(&mut self) -> Result<Option<WindowEvent>, PlatformError> {
        if self.state.events.is_empty() {
            self.link.receive(&mut self.state)?;
        }
        // A key that has gone up meanwhile does not repeat.
        if self.state.events.is_empty() {
            self.state.take_time(Instant::now());
        }
        Ok(self.state.events.pop_front())
    }

    fn wait(
        &mut self,
        news: &WindowHandle,
        timeout: Option<Duration>,
    ) -> Result<(), PlatformError> {
        self.link.wait(news, timeout)
    }

    fn deadline(&self) -> Option<Instant> {
        let keyboard = self.state.seat.keyboard.as_ref();
        let repeat = keyboard.and_then(Keyboard::deadline);
        repeat.into_iter().chain(self.state.pace.deadline()).min()
    }

    fn give_up_stalled(&mut self, _: Instant) -> Result<(), PlatformError> {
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
        Ok(())
    }

    fn show_cursor(&mut self, icon: CursorIcon) -> Result<(), PlatformError> {
        if let Some(pointer) = &mut self.state.seat.pointer {
            pointer.show_cursor(icon);
        }
        Ok(())
    }

    fn set_text_cursor(&mut self, _: Option<Rect>, _: Scale) {}

    fn interrupt_composition(&mut self) {}

    fn offer(&mut self, _: Selection, _: String) -> Result<(), PlatformError> {
        Ok(())
    }

    fn ask(&mut self, _: Paste) -> Result<Option<Pasted>, PlatformError> {
        Ok(None)
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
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
            wl_registry::Event::GlobalRemove { name } => state.remove_global(GlobalName(name)),
            _ => {}
        }
    }
}
