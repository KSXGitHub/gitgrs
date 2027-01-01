//! The connection to the X server.

pub(crate) use atoms::Atoms;

use crate::{error::PlatformError, options::Environment};
use gitgrs_raster::PixelSize;
use std::cell::Cell;
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    errors::{ConnectionError, ReplyError},
    protocol::xproto::{
        ClientMessageEvent, ConnectionExt, EventMask, ImageOrder, Screen, Setup, Timestamp,
        VisualClass, Visualid, Window,
    },
    rust_connection::{ConnectError, RustConnection},
};

mod atoms;

#[cfg(test)]
mod tests;

/// What the pixels of the window are. They are laid out as the canvas has them: blue
/// first, 32 bits each.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WindowVisual {
    pub(crate) id: Visualid,
    pub(crate) depth: u8,
}

pub(crate) struct Display {
    pub(crate) connection: RustConnection,
    pub(crate) screen: usize,
    pub(crate) screen_size: PixelSize,
    pub(crate) root: Window,
    pub(crate) visual: WindowVisual,
    pub(crate) is_root_visual: bool,
    pub(crate) atoms: Atoms,
    last_input: Cell<Timestamp>,
}

impl Display {
    pub(crate) fn connect(environment: &Environment) -> Result<Self, PlatformError> {
        let name = environment
            .display
            .as_deref()
            .ok_or(PlatformError::NoDisplay)?;
        let failure = |source| PlatformError::Connect {
            display: name.to_owned(),
            source: Box::new(source),
        };
        let (connection, screen) = RustConnection::connect(Some(name)).map_err(failure)?;
        let setup = connection.setup();
        let screen_setup = setup
            .roots
            .get(screen)
            .ok_or_else(|| failure(ConnectError::InvalidScreen))?;
        let root = screen_setup.root;
        let screen_size =
            PixelSize::new(screen_setup.width_in_pixels, screen_setup.height_in_pixels);
        let visual = find_visual(setup, screen_setup).ok_or(PlatformError::UnsupportedVisual)?;
        let is_root_visual = visual.id == screen_setup.root_visual;
        let atoms = Atoms::new(&connection)?.reply()?;
        Ok(Self {
            connection,
            screen,
            screen_size,
            root,
            visual,
            is_root_visual,
            atoms,
            last_input: Cell::new(CURRENT_TIME),
        })
    }

    /// When the user last did something in the window, which tells the other programs
    /// of the desktop which of two requests is the newer one.
    pub(crate) fn last_input(&self) -> Timestamp {
        self.last_input.get()
    }

    pub(crate) fn note_input(&self, time: Timestamp) {
        self.last_input.set(time);
    }

    /// Ask the window manager for something about a window.
    pub(crate) fn ask_window_manager(
        &self,
        window: Window,
        kind: u32,
        data: [u32; 5],
    ) -> Result<(), ConnectionError> {
        let message = ClientMessageEvent::new(32, window, kind, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection
            .send_event(false, self.root, mask, message)?;
        Ok(())
    }
}

/// Keep going after an answer that says the other window is gone or refuses, and stop
/// only for a lost connection.
pub(crate) fn unless_lost<Reply>(
    reply: Result<Reply, ReplyError>,
) -> Result<Option<Reply>, ConnectionError> {
    match reply {
        Ok(reply) => Ok(Some(reply)),
        Err(ReplyError::X11Error(_)) => Ok(None),
        Err(ReplyError::ConnectionError(error)) => Err(error),
    }
}

fn find_visual(setup: &Setup, screen: &Screen) -> Option<WindowVisual> {
    if setup.image_byte_order != ImageOrder::LSB_FIRST {
        return None;
    }
    let depths = || {
        screen.allowed_depths.iter().filter(|allowed| {
            setup
                .pixmap_formats
                .iter()
                .filter(|format| format.depth == allowed.depth)
                .any(|format| format.bits_per_pixel == 32)
        })
    };
    let visuals = [24, 32].into_iter().flat_map(|wanted| {
        depths()
            .filter(move |allowed| allowed.depth == wanted)
            .flat_map(move |allowed| allowed.visuals.iter().map(move |visual| (wanted, visual)))
    });
    let usable: Vec<_> = visuals
        .filter(|(_, visual)| visual.class == VisualClass::TRUE_COLOR)
        .filter(|(_, visual)| {
            [visual.red_mask, visual.green_mask, visual.blue_mask] == [0xff_0000, 0xff00, 0xff]
        })
        .map(|(depth, visual)| WindowVisual {
            id: visual.visual_id,
            depth,
        })
        .collect();
    usable
        .iter()
        .find(|visual| visual.id == screen.root_visual)
        .or_else(|| usable.first())
        .copied()
}
