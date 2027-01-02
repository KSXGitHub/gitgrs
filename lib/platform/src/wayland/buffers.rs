//! The pictures that the compositor reads, and how the canvas gets into them.

use super::State;
use crate::{shared_canvas::SharedCanvas, stale::Stale};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use std::{io, os::fd::AsFd};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};

/// The compositor shows one buffer and may still read the one before. A third one lets the
/// next frame begin meanwhile.
const MOST_BUFFERS: usize = 3;

const WHOLE: PixelRect = PixelRect {
    left: 0,
    top: 0,
    right: u16::MAX,
    bottom: u16::MAX,
};

/// Tells the buffers of a window apart.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct BufferIndex(usize);

/// A picture of the window that the compositor can read.
struct Buffer {
    index: BufferIndex,
    picture: SharedCanvas,
    pool: WlShmPool,
    /// `None` until the picture has a size that there is memory for.
    buffer: Option<WlBuffer>,
    size: PixelSize,
    /// The areas of the canvas that this picture does not have yet.
    stale: Stale,
    /// Whether the compositor may still read the picture.
    is_busy: bool,
}

#[derive(Default)]
pub(super) struct Buffers {
    buffers: Vec<Buffer>,
    /// The areas of the canvas that the window does not show yet.
    damage: Stale,
    /// The size of the picture that the window shows.
    shown: Option<PixelSize>,
}

impl Buffers {
    pub(super) fn mark_stale(&mut self, areas: &[PixelRect]) {
        self.damage.add(areas.iter().copied());
        for buffer in &mut self.buffers {
            buffer.stale.add(areas.iter().copied());
        }
    }

    pub(super) fn is_stale(&self) -> bool {
        !self.damage.is_empty()
    }

    /// Whether the window shows a picture of any size.
    pub(super) fn has_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// Whether there is a picture that the compositor does not read.
    pub(super) fn has_free(&self) -> bool {
        self.buffers.len() < MOST_BUFFERS || self.buffers.iter().any(|buffer| !buffer.is_busy)
    }

    /// Give the canvas to a surface, for its next commit. Returns whether it has been, which
    /// takes a free buffer and the memory for it.
    pub(super) fn attach(
        &mut self,
        canvas: &Canvas,
        surface: &WlSurface,
        memory: &WlShm,
        queue: &QueueHandle<State>,
    ) -> bool {
        let size = canvas.size();
        let Some(buffer) = self.free_buffer(size, memory, queue) else {
            return false;
        };
        if buffer.fit(size, queue).is_err() {
            return false;
        }
        let areas = buffer.stale.take_within(size);
        let Some(picture) = &buffer.buffer else {
            return false;
        };
        if buffer.picture.write(canvas, &areas).is_err() {
            buffer.stale.add([WHOLE]);
            return false;
        }
        surface.attach(Some(picture), 0, 0);
        buffer.is_busy = true;
        if self.shown.replace(size) != Some(size) {
            self.damage.add([WHOLE]);
        }
        for area in self.damage.take_within(size) {
            let PixelSize { width, height } = area.size();
            surface.damage_buffer(
                area.left.into(),
                area.top.into(),
                width.into(),
                height.into(),
            );
        }
        true
    }

    /// Find a buffer that the compositor does not read, or make one. One that has the size
    /// already is the best.
    fn free_buffer(
        &mut self,
        size: PixelSize,
        memory: &WlShm,
        queue: &QueueHandle<State>,
    ) -> Option<&mut Buffer> {
        let index = self
            .buffers
            .iter()
            .filter(|buffer| !buffer.is_busy)
            .max_by_key(|buffer| buffer.size == size)
            .map(|buffer| buffer.index);
        let index = match index {
            Some(index) => index,
            None if self.buffers.len() >= MOST_BUFFERS => return None,
            None => {
                let index = BufferIndex(self.buffers.len());
                let buffer = Buffer::new(index, size, memory, queue).ok()?;
                self.buffers.push(buffer);
                index
            }
        };
        self.buffers.get_mut(index.0)
    }

    fn released(&mut self, index: BufferIndex) {
        if let Some(buffer) = self.buffers.get_mut(index.0) {
            buffer.is_busy = false;
        }
    }
}

impl Buffer {
    fn new(
        index: BufferIndex,
        size: PixelSize,
        memory: &WlShm,
        queue: &QueueHandle<State>,
    ) -> io::Result<Self> {
        let mut picture = SharedCanvas::new()?;
        picture.grow(size)?;
        let pool = memory.create_pool(picture.as_fd(), pool_size(&picture)?, queue, ());
        Ok(Self {
            index,
            picture,
            pool,
            buffer: None,
            size,
            stale: Stale::default(),
            is_busy: false,
        })
    }

    /// Give the picture a size. Afterwards it has nothing of the canvas.
    fn fit(&mut self, size: PixelSize, queue: &QueueHandle<State>) -> io::Result<()> {
        if self.buffer.is_some() && self.size == size {
            return Ok(());
        }
        if let Some(buffer) = self.buffer.take() {
            buffer.destroy();
        }
        if !self.picture.has_room(size) {
            self.picture.grow(size)?;
            self.pool.resize(pool_size(&self.picture)?);
        }
        let bytes_per_row = i32::from(size.width).saturating_mul(4);
        let buffer = self.pool.create_buffer(
            0,
            size.width.into(),
            size.height.into(),
            bytes_per_row,
            Format::Xrgb8888,
            queue,
            self.index,
        );
        self.buffer = Some(buffer);
        self.size = size;
        self.stale.add([WHOLE]);
        Ok(())
    }
}

/// The protocol counts the bytes of a pool with an `i32`.
fn pool_size(picture: &SharedCanvas) -> io::Result<i32> {
    i32::try_from(picture.capacity()).map_err(|_| io::ErrorKind::FileTooLarge.into())
}

impl Dispatch<WlBuffer, BufferIndex> for State {
    fn event(
        state: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        index: &BufferIndex,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            state.buffers.released(*index);
        }
    }
}

delegate_noop!(State: ignore WlShm);
delegate_noop!(State: WlShmPool);
