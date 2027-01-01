use crate::{
    display::{Display, unless_lost},
    error::PlatformError,
};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, OwnedFd},
        unix::fs::FileExt,
    },
};
use x11rb::{
    connection::Connection,
    protocol::shm::{ConnectionExt, Seg},
};

/// Memory that the server reads the pixels from, laid out as the canvas is.
pub(super) struct Segment {
    id: Seg,
    memory: File,
    capacity: u64,
}

impl Segment {
    /// Make a segment without room.
    pub(super) fn new(display: &Display) -> Result<Self, PlatformError> {
        let memory = memfd_create("gitgrs-window", MemfdFlags::CLOEXEC).map_err(io::Error::from)?;
        Ok(Self {
            id: display.connection.generate_id()?,
            memory: memory.into(),
            capacity: 0,
        })
    }

    pub(super) fn id(&self) -> Seg {
        self.id
    }

    /// Make room for `bytes` bytes. Returns whether the server can read them.
    ///
    /// The server maps the memory once, so that more room takes another mapping.
    pub(super) fn has_room(
        &mut self,
        display: &Display,
        bytes: usize,
    ) -> Result<bool, PlatformError> {
        let bytes = bytes as u64;
        if bytes <= self.capacity {
            return Ok(true);
        }
        let connection = &display.connection;
        if self.capacity > 0 {
            connection.shm_detach(self.id)?;
        }
        // While the window is pulled larger, most frames find room left.
        let capacity = bytes.saturating_add(bytes / 2);
        let Ok(descriptor) = self.grow(capacity) else {
            return Ok(false);
        };
        let attached = connection.shm_attach_fd(self.id, descriptor, true)?;
        let is_attached = unless_lost(attached.check())?.is_some();
        self.capacity = capacity;
        Ok(is_attached)
    }

    fn grow(&self, capacity: u64) -> io::Result<OwnedFd> {
        self.memory.set_len(capacity)?;
        self.memory.as_fd().try_clone_to_owned()
    }

    pub(super) fn write(&self, canvas: &Canvas, areas: &[PixelRect]) -> io::Result<()> {
        areas
            .iter()
            .try_for_each(|area| self.write_area(canvas, *area))
    }

    fn write_area(&self, canvas: &Canvas, area: PixelRect) -> io::Result<()> {
        let size = canvas.size();
        let offset = |row: u16, column: u16| {
            let pixels = PixelSize::new(size.width, row)
                .area()
                .saturating_add(usize::from(column));
            pixels.saturating_mul(size_of::<u32>())
        };
        if area.size().width == size.width {
            let rows = offset(area.top, 0)..offset(area.bottom, 0);
            let bytes = canvas.bytes().get(rows.clone()).unwrap_or_default();
            return self.memory.write_all_at(bytes, rows.start as u64);
        }
        area.rows().try_for_each(|row| {
            let bytes = canvas.row_bytes(row, area.columns());
            self.memory
                .write_all_at(bytes, offset(row, area.left) as u64)
        })
    }
}

pub(super) fn bytes_of(size: PixelSize) -> usize {
    size.area().saturating_mul(size_of::<u32>())
}
