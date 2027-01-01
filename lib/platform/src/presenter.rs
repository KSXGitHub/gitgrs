//! The way of the pixels from the canvas to the window.

use crate::{
    display::{Display, unless_lost},
    error::PlatformError,
};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use pieces::pieces;
use rustix::net::{AddressFamily, getsockname};
use segment::{Segment, bytes_of};
use std::{iter::once, mem::take};
use x11rb::{
    connection::{Connection, RequestConnection},
    errors::ConnectionError,
    protocol::{
        Event,
        shm::{self, ConnectionExt as _, PutImageRequest},
        xproto::{
            ClientMessageEvent, ConnectionExt as _, CreateGCAux, EventMask, Gcontext, ImageFormat,
            Window,
        },
    },
};

mod pieces;
mod segment;

/// Passing memory to the server by file descriptor came with this version of MIT-SHM.
const SHM_WITH_DESCRIPTORS: (u16, u16) = (1, 2);

/// What the header of a request with pixels takes at most.
const REQUEST_HEADER_BYTES: usize = 32;

/// The most pixels that one request carries. A server that draws a larger one keeps
/// its other clients waiting.
const MOST_PIXELS_PER_REQUEST: usize = 256 * 1024;

/// More areas than this take longer to ask for than the area around them.
const MOST_AREAS: usize = 64;

pub(crate) struct Presenter<'display> {
    display: &'display Display,
    window: Window,
    gc: Gcontext,
    /// `None` where pixels have to travel through the connection.
    segment: Option<Segment>,
    /// The areas of the canvas that the window does not show yet.
    stale: Vec<PixelRect>,
    /// Whether the server is still drawing what it was last given.
    is_drawing: bool,
}

impl<'display> Presenter<'display> {
    pub(crate) fn new(display: &'display Display, window: Window) -> Result<Self, PlatformError> {
        let connection = &display.connection;
        let gc = connection.generate_id()?;
        let without_events = CreateGCAux::new().graphics_exposures(0);
        connection.create_gc(gc, window, &without_events)?;
        let segment = match shares_memory(display)? {
            true => Some(Segment::new(display)?),
            false => None,
        };
        Ok(Self {
            display,
            window,
            gc,
            segment,
            stale: Vec::new(),
            is_drawing: false,
        })
    }

    /// Whether the canvas may be changed and shown.
    pub(crate) fn is_ready(&self) -> bool {
        !self.is_drawing
    }

    pub(crate) fn mark_stale(&mut self, areas: impl IntoIterator<Item = PixelRect>) {
        self.stale.extend(areas);
        if self.stale.len() > MOST_AREAS {
            let around = take(&mut self.stale).into_iter().reduce(union);
            self.stale.extend(around);
        }
    }

    /// Show the stale areas, or keep them for later while the server is still drawing.
    pub(crate) fn present(&mut self, canvas: &Canvas) -> Result<(), PlatformError> {
        if self.is_drawing {
            return Ok(());
        }
        let areas: Vec<_> = take(&mut self.stale)
            .into_iter()
            .map(|area| area.intersect(canvas.size().into()))
            .filter(|area| !area.is_empty())
            .collect();
        let Some(last) = areas.len().checked_sub(1) else {
            return Ok(());
        };
        if self.is_segment_filled(canvas, &areas)? {
            self.draw_from_segment(canvas.size(), &areas, last)?;
        } else {
            self.draw_through_connection(canvas, &areas)?;
        }
        self.is_drawing = true;
        Ok(())
    }

    /// Copy the areas to the shared memory. Without memory to share, the window does
    /// without it from now on.
    fn is_segment_filled(
        &mut self,
        canvas: &Canvas,
        areas: &[PixelRect],
    ) -> Result<bool, PlatformError> {
        let Some(segment) = &mut self.segment else {
            return Ok(false);
        };
        let is_filled = segment.has_room(self.display, bytes_of(canvas.size()))?
            && segment.write(canvas, areas).is_ok();
        if !is_filled {
            self.segment = None;
        }
        Ok(is_filled)
    }

    fn draw_from_segment(
        &self,
        size: PixelSize,
        areas: &[PixelRect],
        last: usize,
    ) -> Result<(), ConnectionError> {
        let Some(segment) = &self.segment else {
            return Ok(());
        };
        for (index, area) in areas.iter().enumerate() {
            let PixelSize { width, height } = area.size();
            let request = PutImageRequest {
                drawable: self.window,
                gc: self.gc,
                total_width: size.width,
                total_height: size.height,
                src_x: area.left,
                src_y: area.top,
                src_width: width,
                src_height: height,
                dst_x: coordinate(area.left),
                dst_y: coordinate(area.top),
                depth: self.display.visual.depth,
                format: ImageFormat::Z_PIXMAP.into(),
                send_event: index == last,
                shmseg: segment.id(),
                offset: 0,
            };
            self.display
                .connection
                .send_trait_request_without_reply(request)?;
        }
        Ok(())
    }

    fn draw_through_connection(
        &self,
        canvas: &Canvas,
        areas: &[PixelRect],
    ) -> Result<(), ConnectionError> {
        let connection = &self.display.connection;
        let most_pixels = connection
            .maximum_request_bytes()
            .saturating_sub(REQUEST_HEADER_BYTES)
            .checked_div(size_of::<u32>())
            .map_or(1, |pixels| pixels.min(MOST_PIXELS_PER_REQUEST));
        for piece in areas.iter().flat_map(|area| pieces(*area, most_pixels)) {
            let bytes: Vec<_> = piece
                .rows()
                .flat_map(|row| canvas.row_bytes(row, piece.columns()))
                .copied()
                .collect();
            connection.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                piece.size().width,
                piece.size().height,
                coordinate(piece.left),
                coordinate(piece.top),
                0,
                self.display.visual.depth,
                &bytes,
            )?;
        }
        // The server sends this back when it has drawn everything before it.
        let kind = self.display.atoms._GITGRS_TRANSFER;
        let message = ClientMessageEvent::new(32, self.window, kind, [0; 5]);
        connection.send_event(false, self.window, EventMask::NO_EVENT, message)?;
        Ok(())
    }

    pub(crate) fn handle(&mut self, event: &Event) {
        match event {
            Event::Expose(event) => self.mark_stale(once(PixelRect {
                left: event.x,
                top: event.y,
                right: event.x.saturating_add(event.width),
                bottom: event.y.saturating_add(event.height),
            })),
            Event::ShmCompletion(_) => self.is_drawing = false,
            Event::ClientMessage(event) if event.type_ == self.display.atoms._GITGRS_TRANSFER => {
                self.is_drawing = false;
            }
            Event::Error(error)
                if error.extension_name.as_deref() == Some(shm::X11_EXTENSION_NAME) =>
            {
                self.segment = None;
                self.is_drawing = false;
                self.mark_stale(once(PixelRect {
                    right: u16::MAX,
                    bottom: u16::MAX,
                    ..PixelRect::default()
                }));
            }
            _ => {}
        }
    }
}

/// A file descriptor reaches the server through a local socket alone.
fn shares_memory(display: &Display) -> Result<bool, ConnectionError> {
    let connection = &display.connection;
    let is_local = getsockname(connection.stream())
        .is_ok_and(|address| address.address_family() == AddressFamily::UNIX);
    let extension = connection.extension_information(shm::X11_EXTENSION_NAME)?;
    if !is_local || extension.is_none() {
        return Ok(false);
    }
    let version = unless_lost(connection.shm_query_version()?.reply())?;
    Ok(version.is_some_and(|version| {
        (version.major_version, version.minor_version) >= SHM_WITH_DESCRIPTORS
    }))
}

fn union(one: PixelRect, other: PixelRect) -> PixelRect {
    PixelRect {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    }
}

fn coordinate(pixel: u16) -> i16 {
    i16::try_from(pixel).unwrap_or(i16::MAX)
}
