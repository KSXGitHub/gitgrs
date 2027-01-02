use crate::{
    pointer_theme::{PointerPicture, PointerTheme, arrow, resize},
    wayland::{
        State,
        fixed_picture::{FixedPicture, share_fixed},
        scale::SurfaceScale,
    },
};
use egui::CursorIcon;
use std::os::fd::AsFd;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_buffer::WlBuffer,
        wl_pointer::WlPointer,
        wl_shm::{Format, WlShm},
        wl_surface::{self, WlSurface},
    },
};
use xcursor::parser::Image;

#[cfg(test)]
mod tests;

/// Marks the surface of the pointer, whose monitors and scale are those of the window.
struct PointerSurface;

/// A pointer that the window draws with the pictures of a theme.
pub(super) struct ThemedCursor {
    queue: QueueHandle<State>,
    memory: WlShm,
    surface: WlSurface,
    theme: PointerTheme,
    scale: SurfaceScale,
    /// The shapes that were shown, each as the compositor has it. `None` for one that no
    /// theme has.
    loaded: Vec<(CursorIcon, Option<Loaded>)>,
}

/// A shape, and the place in it that points, in the unit of the compositor.
#[derive(Clone)]
struct Loaded {
    buffer: WlBuffer,
    hotspot: [i32; 2],
}

impl ThemedCursor {
    pub(super) fn new(state: &State) -> Self {
        let State { queue, globals, .. } = state;
        let surface = globals.compositor.create_surface(queue, PointerSurface);
        Self {
            queue: queue.clone(),
            memory: globals.memory.clone(),
            surface,
            theme: state.status.pointer_theme.clone(),
            scale: state.surface.scale(),
            loaded: Vec::new(),
        }
    }

    pub(super) fn destroy(&mut self) {
        self.forget();
        self.surface.destroy();
    }

    /// Returns whether the shapes are others now.
    pub(super) fn set_theme(&mut self, theme: PointerTheme) -> bool {
        let is_new = self.theme != theme;
        if is_new {
            self.theme = theme;
            self.forget();
        }
        is_new
    }

    /// Returns whether the shapes are others now.
    pub(super) fn set_scale(&mut self, scale: SurfaceScale) -> bool {
        let is_new = self.scale != scale;
        if is_new {
            self.scale = scale;
            self.forget();
        }
        is_new
    }

    fn forget(&mut self) {
        let loaded = self.loaded.drain(..).filter_map(|(_, loaded)| loaded);
        loaded.for_each(|loaded| loaded.buffer.destroy());
    }

    /// Show a shape, or the usual one where the theme lacks it.
    pub(super) fn draw(&mut self, icon: CursorIcon, serial: u32, pointer: &WlPointer) {
        let usual = CursorIcon::Default;
        let Some(loaded) = self.load(icon).or_else(|| self.load(usual)) else {
            return;
        };
        let [left, top] = loaded.hotspot;
        pointer.set_cursor(serial, Some(&self.surface), left, top);
        // GNOME 46 shows a pointer with a viewport as if it had none.
        self.surface.set_buffer_scale(self.scale.whole());
        self.surface.attach(Some(&loaded.buffer), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.surface.commit();
    }

    /// Load a shape on the thread of the window, unlike other files: a shape is small and is
    /// read once, and the pointer would have a wrong one until a worker was done.
    fn load(&mut self, icon: CursorIcon) -> Option<Loaded> {
        if let Some((_, loaded)) = self.loaded.iter().find(|(known, _)| *known == icon) {
            return loaded.clone();
        }
        let height = self.theme.height();
        let factor = self.scale.whole().unsigned_abs();
        let resized = |picture: Image| resize(&picture, height, factor);
        let last_resort = || resized((icon == CursorIcon::Default).then(arrow)?);
        let picture = self
            .theme
            .picture(icon, height.saturating_mul(factor))
            .and_then(resized)
            .or_else(last_resort);
        let loaded = picture.and_then(|picture| self.share(&picture));
        self.loaded.push((icon, loaded.clone()));
        loaded
    }

    /// Hand a picture to the compositor.
    fn share(&self, picture: &PointerPicture) -> Option<Loaded> {
        let (memory, bytes) = share_fixed(&picture.pixels)?;
        let queue = &self.queue;
        let pool = self.memory.create_pool(memory.as_fd(), bytes, queue, ());
        let [width, height] = picture.size;
        let stride = width.saturating_mul(4);
        let format = Format::Argb8888;
        let buffer = pool.create_buffer(0, width, height, stride, format, queue, FixedPicture);
        pool.destroy();
        Some(Loaded {
            buffer,
            hotspot: picture.hotspot,
        })
    }
}

impl Dispatch<WlSurface, PointerSurface> for State {
    fn event(
        _: &mut Self,
        _: &WlSurface,
        _: wl_surface::Event,
        _: &PointerSurface,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
