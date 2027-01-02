use crate::{
    error::PlatformError,
    shared_picture::SharedPicture,
    x11::display::{Display, unless_lost},
};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use std::{
    io,
    os::fd::{AsFd, OwnedFd},
};
use x11rb::{
    connection::Connection,
    protocol::shm::{ConnectionExt, Seg},
};

/// Memory that the server reads the pixels from.
pub(super) struct Segment {
    id: Seg,
    picture: SharedPicture,
}

impl Segment {
    /// Make a segment without room.
    pub(super) fn new(display: &Display) -> Result<Self, PlatformError> {
        let picture = SharedPicture::new()?;
        Ok(Self {
            id: display.connection.generate_id()?,
            picture,
        })
    }

    pub(super) fn id(&self) -> Seg {
        self.id
    }

    /// Make room for a picture. Returns whether the server can read it.
    ///
    /// The server maps the memory once, so that more room takes another mapping.
    pub(super) fn has_room(
        &mut self,
        display: &Display,
        size: PixelSize,
    ) -> Result<bool, PlatformError> {
        if self.picture.has_room(size) {
            return Ok(true);
        }
        let connection = &display.connection;
        if self.picture.capacity() > 0 {
            connection.shm_detach(self.id)?;
        }
        let Ok(descriptor) = self.grow(size) else {
            return Ok(false);
        };
        let attached = connection.shm_attach_fd(self.id, descriptor, true)?;
        Ok(unless_lost(attached.check())?.is_some())
    }

    fn grow(&mut self, size: PixelSize) -> io::Result<OwnedFd> {
        self.picture.grow(size)?;
        self.picture.as_fd().try_clone_to_owned()
    }

    pub(super) fn write(&self, canvas: &Canvas, areas: &[PixelRect]) -> io::Result<()> {
        self.picture.write(canvas, areas)
    }
}
