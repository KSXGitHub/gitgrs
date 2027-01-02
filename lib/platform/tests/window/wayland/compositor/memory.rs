use super::State;
use std::{fs::File, os::unix::fs::FileExt, sync::Mutex};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource, WEnum,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_shm::{self, Format, WlShm},
        wl_shm_pool::{self, WlShmPool},
    },
};

/// The memory that a window shares.
pub(crate) struct Pool {
    file: File,
    bytes: Mutex<i32>,
}

/// Where a picture is in the memory.
pub(crate) struct Picture {
    file: File,
    offset: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
    stride: usize,
}

impl Picture {
    /// The pixels as blue, green and red.
    pub(crate) fn pixels(&self) -> Vec<[u8; 3]> {
        let mut bytes = vec![0; self.stride * self.height];
        self.file
            .read_exact_at(&mut bytes, self.offset as u64)
            .unwrap();
        let (pixels, _) = bytes.as_chunks();
        pixels
            .iter()
            .map(|[blue, green, red, _]| [*blue, *green, *red])
            .collect()
    }
}

/// A picture that the compositor shows.
pub(crate) struct Attached {
    pub(crate) buffer: WlBuffer,
    pub(crate) pixels: Vec<[u8; 3]>,
}

impl Attached {
    pub(crate) fn new(buffer: WlBuffer) -> Self {
        let pixels = buffer.data::<Picture>().unwrap().pixels();
        Self { buffer, pixels }
    }

    pub(crate) fn is_unchanged(&self) -> bool {
        let picture = self.buffer.data::<Picture>().unwrap();
        !self.buffer.is_alive() || picture.pixels() == self.pixels
    }
}

impl Dispatch<WlShm, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            let pool = Pool {
                file: fd.into(),
                bytes: Mutex::new(size),
            };
            init.init(id, pool);
        }
    }
}

impl Dispatch<WlShmPool, Pool> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Pool,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => {
                let room = *pool.bytes.lock().unwrap();
                if offset < 0 || width <= 0 || height <= 0 || stride != width * 4 {
                    state.fault(format!("a picture of {width}x{height} with {stride}"));
                }
                if offset + stride * height > room {
                    state.fault("a picture that is larger than its memory");
                }
                let formats = [Format::Argb8888, Format::Xrgb8888];
                if !formats.map(WEnum::Value).contains(&format) {
                    state.fault("a picture in a format that not every compositor knows");
                }
                let side = |length: i32| usize::try_from(length).unwrap();
                let picture = Picture {
                    file: pool.file.try_clone().unwrap(),
                    offset: side(offset),
                    width: side(width),
                    height: side(height),
                    stride: side(stride),
                };
                init.init(id, picture);
            }
            wl_shm_pool::Request::Resize { size } => {
                let mut room = pool.bytes.lock().unwrap();
                if size < *room {
                    state.fault("memory that becomes smaller");
                }
                *room = size;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, Picture> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlBuffer,
        _: wl_buffer::Request,
        _: &Picture,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
