//! Pictures that never change, in memory that the compositor can read.

use super::State;
use rustix::fs::{MemfdFlags, memfd_create};
use std::{fs::File, io::Write};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::wl_buffer::{self, WlBuffer},
};

/// Marks a picture that stays as it is, so that it does not matter who still reads it.
pub(super) struct FixedPicture;

/// Put the bytes of pictures that stay as they are into memory for the compositor. Returns the
/// memory and its size.
pub(super) fn share_fixed(bytes: &[u8]) -> Option<(File, i32)> {
    let mut memory = File::from(memfd_create("gitgrs-picture", MemfdFlags::CLOEXEC).ok()?);
    memory.write_all(bytes).ok()?;
    Some((memory, i32::try_from(bytes.len()).ok()?))
}

impl Dispatch<WlBuffer, FixedPicture> for State {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        _: wl_buffer::Event,
        _: &FixedPicture,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
