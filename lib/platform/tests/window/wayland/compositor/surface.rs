use super::{
    State,
    memory::{Attached, Picture},
};
use std::mem::take;
use wayland_protocols::{
    wp::fractional_scale::v1::server::wp_fractional_scale_v1::WpFractionalScaleV1,
    xdg::{
        decoration::zv1::server::zxdg_toplevel_decoration_v1::{Mode, ZxdgToplevelDecorationV1},
        shell::server::{
            xdg_surface::XdgSurface,
            xdg_toplevel::{ResizeEdge, State as ToplevelState, XdgToplevel},
        },
    },
};
use wayland_server::{
    Resource,
    protocol::{wl_buffer::WlBuffer, wl_callback::WlCallback, wl_surface::WlSurface},
};

mod requests;

/// What a window asked of the compositor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wish {
    Maximized(bool),
    Minimized,
    Move(u32),
    Resize(u32, ResizeEdge),
    Menu(u32, (i32, i32)),
}

/// What the next commit brings.
#[derive(Default)]
struct Pending {
    buffer: Option<WlBuffer>,
    damage: Vec<[i32; 4]>,
    callbacks: Vec<WlCallback>,
}

/// What the compositor shows of a surface.
#[derive(Default)]
pub(crate) struct Shown {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<[u8; 3]>,
    /// How many pictures there were.
    pub(crate) count: usize,
    /// The areas of the last picture: left, top, width and height.
    pub(crate) damage: Vec<[i32; 4]>,
}

/// What a window says about itself.
#[derive(Default)]
pub(crate) struct Description {
    pub(crate) title: String,
    pub(crate) app_id: String,
    pub(crate) min_size: (i32, i32),
    pub(crate) decoration: Option<Mode>,
    /// What the mode was set on.
    decoration_object: Option<ZxdgToplevelDecorationV1>,
    pub(crate) buffer_scale: i32,
    /// The size that the picture is shown at.
    pub(crate) destination: Option<(i32, i32)>,
}

pub(crate) struct TestSurface {
    pub(crate) surface: WlSurface,
    pub(crate) shell: Option<XdgSurface>,
    pub(crate) toplevel: Option<XdgToplevel>,
    pub(crate) fraction: Option<WpFractionalScaleV1>,
    pub(crate) description: Description,
    pub(crate) wishes: Vec<Wish>,
    pub(crate) shown: Shown,
    pending: Pending,
    /// The pictures that the compositor still reads, the newest one last.
    pub(crate) attached: Vec<Attached>,
    configure: Configures,
}

#[derive(Default)]
struct Configures {
    /// The serials that the window has not acknowledged.
    unacknowledged: Vec<u32>,
    is_acknowledged: bool,
}

impl TestSurface {
    fn new(surface: WlSurface) -> Self {
        Self {
            surface,
            shell: None,
            toplevel: None,
            fraction: None,
            description: Description {
                buffer_scale: 1,
                ..Description::default()
            },
            wishes: Vec::new(),
            shown: Shown::default(),
            pending: Pending::default(),
            attached: Vec::new(),
            configure: Configures::default(),
        }
    }

    /// Whether the window has done everything that the compositor told it to.
    pub(crate) fn has_acknowledged(&self) -> bool {
        self.configure.unacknowledged.is_empty()
    }

    /// Take the areas that the window calls damaged, and nothing else.
    fn compose(&mut self, picture: &Picture, pixels: &[[u8; 3]], damage: Vec<[i32; 4]>) {
        let shown = &mut self.shown;
        if (shown.width, shown.height) != (picture.width, picture.height) {
            shown.pixels = vec![[1, 2, 3]; picture.width * picture.height];
            (shown.width, shown.height) = (picture.width, picture.height);
        }
        for area in &damage {
            let [left, top, width, height] = area.map(|length| usize::try_from(length).unwrap());
            let right = (left + width).min(shown.width);
            for row in top..(top + height).min(shown.height) {
                let pixels_of_row = row * shown.width + left..row * shown.width + right;
                let target = &mut shown.pixels[pixels_of_row.clone()];
                target
                    .iter_mut()
                    .zip(&pixels[pixels_of_row])
                    .for_each(|(target, pixel)| *target = *pixel);
            }
        }
        shown.damage = damage;
        shown.count += 1;
    }
}

impl State {
    pub(crate) fn surface_of(&mut self, surface: &WlSurface) -> &mut TestSurface {
        let mut surfaces = self.surfaces.iter_mut();
        surfaces.find(|known| known.surface == *surface).unwrap()
    }

    /// Tell the window its size and its states. Zero leaves the size to the window.
    pub(crate) fn configure(&mut self, size: (i32, i32), states: &[ToplevelState]) {
        let surface = self.window().surface.clone();
        self.configure_surface(&surface, size, states);
    }

    fn configure_surface(
        &mut self,
        surface: &WlSurface,
        size: (i32, i32),
        states: &[ToplevelState],
    ) {
        let serial = self.next_serial();
        let bounds = self.behaviour.bounds;
        let window = self.surface_of(surface);
        let states = states.iter().map(|state| u32::from(*state));
        let states = states.flat_map(u32::to_ne_bytes).collect();
        let toplevel = window.toplevel.as_ref().unwrap();
        toplevel.configure_bounds(bounds.0, bounds.1);
        toplevel.configure(size.0, size.1, states);
        window.shell.as_ref().unwrap().configure(serial);
        window.configure.unacknowledged.push(serial);
    }

    fn commit(&mut self, surface: &WlSurface) {
        let behaviour = self.behaviour.clone();
        let known = self.surface_of(surface);
        let Pending {
            buffer,
            damage,
            callbacks,
        } = take(&mut known.pending);
        let Some(buffer) = buffer else {
            if known.configure.is_acknowledged || known.toplevel.is_none() {
                finish(callbacks);
            } else if behaviour.configures {
                self.configure_surface(surface, (0, 0), &[]);
            }
            return;
        };
        let is_early = known.toplevel.is_some() && !known.configure.is_acknowledged;
        let attached = Attached::new(buffer);
        let picture = attached.buffer.data::<Picture>().unwrap();
        known.compose(picture, &attached.pixels, damage);
        let before: Vec<_> = match behaviour.releases {
            true => take(&mut known.attached),
            false => Vec::new(),
        };
        known.attached.push(attached);
        if is_early {
            self.fault("a picture before the window was given a size");
        }
        before
            .into_iter()
            .for_each(|attached| self.release(attached));
        match behaviour.shows {
            true => finish(callbacks),
            false => self.surface_of(surface).pending.callbacks = callbacks,
        }
    }

    /// Say that everything so far was shown.
    pub(crate) fn show_late(&mut self) {
        finish(take(&mut self.window().pending.callbacks));
    }

    /// Give back every picture, the one on the screen included.
    pub(crate) fn release_all(&mut self) {
        let attached = take(&mut self.window().attached);
        attached
            .into_iter()
            .for_each(|attached| self.release(attached));
    }
}

fn finish(callbacks: Vec<WlCallback>) {
    callbacks.iter().for_each(|callback| callback.done(0));
}
