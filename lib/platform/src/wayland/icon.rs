//! The icon of a window, for a desktop that finds no launcher with the name of the window.

use super::{State, globals::Globals};
use egui::ColorImage;
use rustix::fs::{MemfdFlags, memfd_create};
use std::{fs::File, io::Write, os::fd::AsFd};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_shm::Format,
    },
};
use wayland_protocols::xdg::{
    shell::client::xdg_toplevel::XdgToplevel,
    toplevel_icon::v1::client::{
        xdg_toplevel_icon_manager_v1::XdgToplevelIconManagerV1,
        xdg_toplevel_icon_v1::XdgToplevelIconV1,
    },
};

#[cfg(test)]
mod tests;

/// The widest picture that is offered as an icon.
const WIDEST: usize = 256;

/// Marks the picture of an icon, which never changes.
struct IconPicture;

/// Where a picture is in the memory with all of them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Place {
    offset: i32,
    side: i32,
}

/// Give a window its icon. Without the memory for it, the window has none.
pub(super) fn show(
    globals: &Globals,
    toplevel: &XdgToplevel,
    pictures: &[ColorImage],
    queue: &QueueHandle<State>,
) {
    let (bytes, places) = lay_out(pictures);
    let Some(manager) = globals
        .desktop
        .icons
        .as_ref()
        .filter(|_| !places.is_empty())
    else {
        return;
    };
    let Some((memory, size)) = share(&bytes) else {
        return;
    };
    let pool = globals.memory.create_pool(memory.as_fd(), size, queue, ());
    let icon = manager.create_icon(queue, ());
    for Place { offset, side } in places {
        let stride = side.saturating_mul(4);
        let format = Format::Argb8888;
        let picture = pool.create_buffer(offset, side, side, stride, format, queue, IconPicture);
        icon.add_buffer(&picture, 1);
    }
    manager.set_icon(toplevel, Some(&icon));
    icon.destroy();
    pool.destroy();
}

fn share(bytes: &[u8]) -> Option<(File, i32)> {
    let mut memory = File::from(memfd_create("gitgrs-icon", MemfdFlags::CLOEXEC).ok()?);
    memory.write_all(bytes).ok()?;
    Some((memory, i32::try_from(bytes.len()).ok()?))
}

/// Put the square pictures one after the other, as the protocol has their pixels: blue
/// first, with the colours multiplied by alpha.
fn lay_out(pictures: &[ColorImage]) -> (Vec<u8>, Vec<Place>) {
    let mut bytes = Vec::new();
    let mut places = Vec::new();
    for picture in pictures {
        let [width, height] = picture.resolution();
        if width != height || !(1..=WIDEST).contains(&width) {
            continue;
        }
        let place = i32::try_from(bytes.len())
            .ok()
            .zip(i32::try_from(width).ok());
        places.extend(place.map(|(offset, side)| Place { offset, side }));
        bytes.extend(picture.pixels().iter().flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.to_array();
            [blue, green, red, alpha]
        }));
    }
    (bytes, places)
}

impl Dispatch<WlBuffer, IconPicture> for State {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        _: wl_buffer::Event,
        _: &IconPicture,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore XdgToplevelIconManagerV1);
delegate_noop!(State: XdgToplevelIconV1);
