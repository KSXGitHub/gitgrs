use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{
    fs::File,
    io,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::fs::FileExt,
    },
};

#[cfg(test)]
mod tests;

/// A canvas in memory that another program reads, written anew wherever the window changes.
pub(crate) struct SharedCanvas {
    memory: File,
    capacity: u64,
}

impl SharedCanvas {
    /// Make one without room.
    pub(crate) fn new() -> io::Result<Self> {
        let memory = memfd_create("gitgrs-window", MemfdFlags::CLOEXEC)?;
        Ok(Self {
            memory: memory.into(),
            capacity: 0,
        })
    }

    /// How many bytes there is room for.
    pub(crate) fn capacity(&self) -> u64 {
        self.capacity
    }

    pub(crate) fn has_room(&self, size: PixelSize) -> bool {
        bytes_of(size) <= self.capacity
    }

    /// Make room for a picture of this size and for one that is somewhat larger. While the
    /// window is pulled larger, most frames find room left.
    pub(crate) fn grow(&mut self, size: PixelSize) -> io::Result<()> {
        let bytes = bytes_of(size);
        let capacity = bytes.saturating_add(bytes / 2);
        self.memory.set_len(capacity)?;
        self.capacity = capacity;
        Ok(())
    }

    pub(crate) fn write(&self, canvas: &Canvas, areas: &[PixelRect]) -> io::Result<()> {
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

impl AsFd for SharedCanvas {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.memory.as_fd()
    }
}

fn bytes_of(size: PixelSize) -> u64 {
    size.area().saturating_mul(size_of::<u32>()) as u64
}
