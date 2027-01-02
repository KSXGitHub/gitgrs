//! The X window, and what it and the window manager tell each other about it.

use crate::{
    error::PlatformError,
    options::WindowOptions,
    scale::Scale,
    units::{LONGEST_SIDE, pixel_position, pixel_size},
    window::ResizeEdge,
    x11::display::{Display, unless_lost},
};
use egui::{Pos2, Vec2};
use gitgrs_raster::PixelSize;
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    errors::ConnectionError,
    protocol::{
        sync::{ConnectionExt as _, Counter, Int64},
        xproto::{
            Atom, AtomEnum, ButtonPressEvent, ClientMessageEvent, ConfigureNotifyEvent,
            ConfigureWindowAux, ConnectionExt, EventMask, InputFocus, StackMode, Window,
        },
    },
};

mod properties;

/// The `_NET_WM_MOVERESIZE` directions that are no edge.
const MOVE: u32 = 8;
/// The `_NET_WM_STATE` action that turns a state off if it is on.
const TOGGLE: u32 = 2;
/// The value of `WM_CHANGE_STATE` for a minimised window.
const ICONIC: u32 = 3;
/// Says to the window manager that a request comes from an ordinary app.
const FROM_APP: u32 = 1;
/// This bit in the type of an event says that a program sent it, and not the server.
const SENT: u8 = 0x80;
/// X.org gives this id to the pointer that every window gets its events from.
const CORE_POINTER: u32 = 2;

/// What a message of the window manager asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Demand {
    Close,
    Nothing,
}

/// A mouse button that went down, which the window manager needs to take over a drag.
#[derive(Clone, Copy, Debug)]
struct Press {
    button: u8,
    root_x: i16,
    root_y: i16,
}

pub(crate) struct Surface<'display> {
    display: &'display Display,
    window: Window,
    size: PixelSize,
    /// The `_NET_WM_STATE` of the window.
    states: Vec<Atom>,
    /// The `_NET_SUPPORTED` of the window manager.
    supported: Vec<Atom>,
    is_mapped: bool,
    last_press: Option<Press>,
    /// `None` if the server has no counters.
    resize_counter: Option<Counter>,
    /// What the counter has to reach once the size that comes next is drawn.
    announced: Option<Int64>,
    /// What the counter has to reach once the current size is drawn.
    unacknowledged: Option<Int64>,
}

impl<'display> Surface<'display> {
    /// Create the window without showing it.
    pub(crate) fn new(
        display: &'display Display,
        options: &WindowOptions,
        scale: Scale,
    ) -> Result<Self, PlatformError> {
        let connection = &display.connection;
        let window = connection.generate_id()?;
        let size = pixel_size(options.size, scale);
        // The size may be from a larger screen, and not every window manager corrects it.
        let screen = display.screen_size;
        let size = PixelSize::new(size.width.min(screen.width), size.height.min(screen.height));
        properties::create(display, window, size)?;
        let resize_counter = properties::resize_counter(display)?;
        let mut surface = Self {
            display,
            window,
            size,
            states: Vec::new(),
            supported: Vec::new(),
            is_mapped: false,
            last_press: None,
            resize_counter,
            announced: None,
            unacknowledged: None,
        };
        properties::describe(display, window, options, resize_counter)?;
        surface.set_title(&options.title)?;
        surface.set_min_size(options.min_size, scale)?;
        surface.read_supported()?;
        Ok(surface)
    }

    pub(crate) fn window(&self) -> Window {
        self.window
    }

    pub(crate) fn size(&self) -> PixelSize {
        self.size
    }

    pub(crate) fn is_maximized(&self) -> bool {
        let atoms = &self.display.atoms;
        self.is_in(atoms._NET_WM_STATE_MAXIMIZED_HORZ)
            && self.is_in(atoms._NET_WM_STATE_MAXIMIZED_VERT)
    }

    /// Whether the user cannot see the window because it is minimised or on another
    /// workspace.
    pub(crate) fn is_hidden(&self) -> bool {
        !self.is_mapped || self.is_in(self.display.atoms._NET_WM_STATE_HIDDEN)
    }

    pub(crate) fn has_window_menu(&self) -> bool {
        self.supports(self.display.atoms._GTK_SHOW_WINDOW_MENU)
    }

    fn is_in(&self, state: Atom) -> bool {
        self.states.contains(&state)
    }

    fn supports(&self, feature: Atom) -> bool {
        self.supported.contains(&feature)
    }

    pub(crate) fn map(&self) -> Result<(), ConnectionError> {
        self.display.connection.map_window(self.window)?;
        Ok(())
    }

    pub(crate) fn unmap(&self) -> Result<(), ConnectionError> {
        self.display.connection.unmap_window(self.window)?;
        Ok(())
    }

    pub(crate) fn set_mapped(&mut self, is_mapped: bool) {
        self.is_mapped = is_mapped;
    }

    /// Take a size. Returns whether it has to be drawn.
    ///
    /// The server reports every new size itself. A window manager sends this event when the
    /// size has not changed, so the size in an event from a program is ignored.
    pub(crate) fn resized(&mut self, event: &ConfigureNotifyEvent) -> bool {
        let side = |length: u16| length.clamp(1, LONGEST_SIDE);
        let size = match event.response_type & SENT {
            0 => PixelSize::new(side(event.width), side(event.height)),
            _ => self.size,
        };
        let is_new = size != self.size;
        self.size = size;
        self.unacknowledged = self.announced.take().or(self.unacknowledged);
        is_new || self.unacknowledged.is_some()
    }

    pub(crate) fn pressed(&mut self, event: &ButtonPressEvent) {
        self.last_press = Some(Press {
            button: event.detail,
            root_x: event.root_x,
            root_y: event.root_y,
        });
    }

    pub(crate) fn set_title(&self, title: &str) -> Result<(), ConnectionError> {
        properties::set_title(self.display, self.window, title)
    }

    pub(crate) fn set_min_size(&self, size: Vec2, scale: Scale) -> Result<(), ConnectionError> {
        properties::set_min_size(self.display, self.window, pixel_size(size, scale))
    }

    /// Ask for another size, as when the scale changes.
    pub(crate) fn resize(&self, size: PixelSize) -> Result<(), ConnectionError> {
        let size = ConfigureWindowAux::new()
            .width(u32::from(size.width))
            .height(u32::from(size.height));
        self.display
            .connection
            .configure_window(self.window, &size)?;
        Ok(())
    }

    pub(crate) fn read_states(&mut self) -> Result<(), ConnectionError> {
        self.states = self.atoms_of(self.window, self.display.atoms._NET_WM_STATE)?;
        Ok(())
    }

    pub(crate) fn read_supported(&mut self) -> Result<(), ConnectionError> {
        self.supported = self.atoms_of(self.display.root, self.display.atoms._NET_SUPPORTED)?;
        Ok(())
    }

    fn atoms_of(&self, window: Window, property: Atom) -> Result<Vec<Atom>, ConnectionError> {
        let reply = self
            .display
            .connection
            .get_property(false, window, property, AtomEnum::ATOM, 0, u32::MAX)?
            .reply();
        let atoms = unless_lost(reply)?;
        Ok(atoms
            .iter()
            .filter_map(|reply| reply.value32())
            .flatten()
            .collect())
    }

    pub(crate) fn minimize(&self) -> Result<(), ConnectionError> {
        self.ask(self.display.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0])
    }

    pub(crate) fn toggle_maximize(&self) -> Result<(), ConnectionError> {
        let atoms = &self.display.atoms;
        let both = [
            TOGGLE,
            atoms._NET_WM_STATE_MAXIMIZED_HORZ,
            atoms._NET_WM_STATE_MAXIMIZED_VERT,
            FROM_APP,
            0,
        ];
        self.ask(atoms._NET_WM_STATE, both)
    }

    /// Have the window manager move the window with the pointer. Returns whether it does.
    pub(crate) fn begin_move(&self) -> Result<bool, ConnectionError> {
        self.begin_drag(MOVE)
    }

    /// Have the window manager resize the window with the pointer. Returns whether it does.
    pub(crate) fn begin_resize(&self, edge: ResizeEdge) -> Result<bool, ConnectionError> {
        self.begin_drag(edge as u32)
    }

    fn begin_drag(&self, direction: u32) -> Result<bool, ConnectionError> {
        let kind = self.display.atoms._NET_WM_MOVERESIZE;
        let Some(press) = self.last_press.filter(|_| self.supports(kind)) else {
            return Ok(false);
        };
        self.release_pointer()?;
        let drag = [
            i32::from(press.root_x).cast_unsigned(),
            i32::from(press.root_y).cast_unsigned(),
            direction,
            press.button.into(),
            FROM_APP,
        ];
        self.ask(kind, drag)?;
        Ok(true)
    }

    /// Returns whether the window manager shows a menu.
    pub(crate) fn show_window_menu(
        &self,
        position: Pos2,
        scale: Scale,
    ) -> Result<bool, ConnectionError> {
        if !self.has_window_menu() {
            return Ok(false);
        }
        let connection = &self.display.connection;
        let (x, y) = pixel_position(position, scale);
        let reply = connection
            .translate_coordinates(self.window, self.display.root, x, y)?
            .reply();
        let Some(on_screen) = unless_lost(reply)? else {
            return Ok(false);
        };
        self.release_pointer()?;
        let place = [
            CORE_POINTER,
            i32::from(on_screen.dst_x).cast_unsigned(),
            i32::from(on_screen.dst_y).cast_unsigned(),
            0,
            0,
        ];
        self.ask(self.display.atoms._GTK_SHOW_WINDOW_MENU, place)?;
        Ok(true)
    }

    /// End the grab that X starts when a button goes down, so that the window manager
    /// can start its own.
    fn release_pointer(&self) -> Result<(), ConnectionError> {
        self.display.connection.ungrab_pointer(CURRENT_TIME)?;
        Ok(())
    }

    /// Bring the window to the front and give it the focus.
    pub(crate) fn raise(&self) -> Result<(), ConnectionError> {
        let connection = &self.display.connection;
        let activate = self.display.atoms._NET_ACTIVE_WINDOW;
        let time = self.display.last_input();
        if self.supports(activate) {
            return self.ask(activate, [FROM_APP, time, self.window, 0, 0]);
        }
        connection.map_window(self.window)?;
        let to_front = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        connection.configure_window(self.window, &to_front)?;
        connection.set_input_focus(InputFocus::PARENT, self.window, CURRENT_TIME)?;
        Ok(())
    }

    fn ask(&self, kind: Atom, data: [u32; 5]) -> Result<(), ConnectionError> {
        self.display.ask_window_manager(self.window, kind, data)
    }

    /// Take a `WM_PROTOCOLS` message.
    pub(crate) fn obey(&mut self, event: &ClientMessageEvent) -> Result<Demand, ConnectionError> {
        let atoms = &self.display.atoms;
        if event.type_ != atoms.WM_PROTOCOLS || event.format != 32 {
            return Ok(Demand::Nothing);
        }
        let [protocol, time, low, high, _] = event.data.as_data32();
        if protocol == atoms.WM_DELETE_WINDOW {
            self.display.note_input(time);
            return Ok(Demand::Close);
        }
        if protocol == atoms._NET_WM_PING {
            self.answer_ping(*event)?;
        } else if protocol == atoms._NET_WM_SYNC_REQUEST {
            self.announced = Some(Int64 {
                hi: high.cast_signed(),
                lo: low,
            });
        }
        Ok(Demand::Nothing)
    }

    fn answer_ping(&self, ping: ClientMessageEvent) -> Result<(), ConnectionError> {
        let root = self.display.root;
        let pong = ClientMessageEvent {
            window: root,
            ..ping
        };
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.display
            .connection
            .send_event(false, root, mask, pong)?;
        Ok(())
    }

    /// Tell the window manager that the size it asked for is on the screen.
    pub(crate) fn acknowledge_resize(&mut self) -> Result<(), ConnectionError> {
        let value = self.unacknowledged.take();
        if let (Some(counter), Some(value)) = (self.resize_counter, value) {
            self.display.connection.sync_set_counter(counter, value)?;
        }
        Ok(())
    }
}
