use crate::{
    pointer_theme::PointerTheme,
    wayland::{
        State,
        memory::{FixedPicture, share},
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
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use xcursor::parser::Image;

/// Marks the surface of the pointer, whose monitors and scale are those of the window.
struct PointerSurface;

/// A pointer that the window draws with the pictures of a theme.
pub(super) struct ThemedCursor {
    queue: QueueHandle<State>,
    memory: WlShm,
    surface: WlSurface,
    /// `None` where the compositor enlarges every picture itself.
    viewport: Option<WpViewport>,
    theme: PointerTheme,
    scale: SurfaceScale,
    /// The shapes that were shown, each as the compositor has it. `None` for one that no
    /// theme has.
    loaded: Vec<(CursorIcon, Option<Loaded>)>,
}

/// A shape, with its lengths in the unit of the compositor.
#[derive(Clone)]
struct Loaded {
    buffer: WlBuffer,
    size: [i32; 2],
    hotspot: [i32; 2],
}

impl ThemedCursor {
    pub(super) fn new(state: &State) -> Self {
        let State { queue, globals, .. } = state;
        let surface = globals.compositor.create_surface(queue, PointerSurface);
        let viewports = globals.viewports.as_ref();
        Self {
            queue: queue.clone(),
            memory: globals.memory.clone(),
            viewport: viewports.map(|viewports| viewports.get_viewport(&surface, queue, ())),
            surface,
            theme: state.status.pointer_theme.clone(),
            scale: state.surface.scale(),
            loaded: Vec::new(),
        }
    }

    pub(super) fn destroy(&mut self) {
        self.forget();
        self.viewport.iter().for_each(WpViewport::destroy);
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
        if let Some(viewport) = &self.viewport {
            let [width, height] = loaded.size;
            viewport.set_destination(width, height);
        }
        self.surface.attach(Some(&loaded.buffer), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.surface.commit();
    }

    fn load(&mut self, icon: CursorIcon) -> Option<Loaded> {
        if let Some((_, loaded)) = self.loaded.iter().find(|(known, _)| *known == icon) {
            return loaded.clone();
        }
        let height = self.theme.height();
        let pixels = match &self.viewport {
            Some(_) => self.scale.pixels(height),
            None => height,
        };
        let picture = self.theme.picture(icon, pixels);
        let loaded = picture.and_then(|picture| self.share(&picture, height));
        self.loaded.push((icon, loaded.clone()));
        loaded
    }

    /// Hand a picture to the compositor.
    fn share(&self, picture: &Image, height: u32) -> Option<Loaded> {
        // Whatever their name says, the bytes are as in the file, which begins with blue.
        let (memory, bytes) = share(&picture.pixels_rgba)?;
        let queue = &self.queue;
        let pool = self.memory.create_pool(memory.as_fd(), bytes, queue, ());
        let size = [picture.width, picture.height];
        let [width, rows] = size.map(|side| i32::try_from(side).unwrap_or(1));
        let stride = width.saturating_mul(4);
        let format = Format::Argb8888;
        let buffer = pool.create_buffer(0, width, rows, stride, format, queue, FixedPicture);
        pool.destroy();
        let (shown, drawn) = match &self.viewport {
            Some(_) => (height, picture.size),
            // A pixel takes one unit.
            None => (1, 1),
        };
        let logical = |length| scaled(length, shown, drawn);
        Some(Loaded {
            buffer,
            size: size.map(|side| logical(side).max(1)),
            hotspot: [picture.xhot, picture.yhot].map(logical),
        })
    }
}

/// Multiply a length by a fraction, and round to the closest number.
fn scaled(length: u32, numerator: u32, denominator: u32) -> i32 {
    let parts = length.saturating_mul(numerator);
    let rounded = parts
        .saturating_add(denominator / 2)
        .checked_div(denominator);
    rounded
        .map(i32::try_from)
        .and_then(Result::ok)
        .unwrap_or(i32::MAX)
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
