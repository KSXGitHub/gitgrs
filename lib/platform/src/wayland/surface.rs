//! The window, and what it and the compositor tell each other about it.

use super::{
    State,
    globals::{Globals, Scaling},
    icon,
    scale::{LogicalPosition, LogicalSize, SurfaceScale},
    serial::Serial,
};
use crate::{
    options::{Decorations, WindowOptions},
    scale::Scale,
    window::ResizeEdge,
    window_system::WindowEvent,
};
use egui::Vec2;
use gitgrs_raster::PixelSize;
use states::{States, has_window_menu};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{
        wl_compositor::WlCompositor,
        wl_seat::WlSeat,
        wl_surface::{self, WlSurface},
    },
};
use wayland_protocols::{
    wp::{
        fractional_scale::v1::client::{
            wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            wp_fractional_scale_v1::{self, WpFractionalScaleV1},
        },
        viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    xdg::{
        decoration::zv1::client::{
            zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
            zxdg_toplevel_decoration_v1::{Mode, ZxdgToplevelDecorationV1},
        },
        shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::{self, XdgToplevel},
            xdg_wm_base::{self, XdgWmBase},
        },
    },
};

mod states;

/// The most characters of a title. A message of the protocol holds 4096 bytes.
const LONGEST_TITLE: usize = 512;

/// What the protocol splits a window into.
struct Objects {
    surface: WlSurface,
    shell: XdgSurface,
    toplevel: XdgToplevel,
    /// `None` where the scale is a whole number.
    viewport: Option<WpViewport>,
    /// `None` where no bar but that of the app is ever drawn.
    decoration: Option<ZxdgToplevelDecorationV1>,
}

/// The size that the compositor asks for, until all of its wishes are complete.
#[derive(Clone, Copy, Debug, Default)]
struct Wish {
    /// `None` leaves the size to the window.
    size: Option<LogicalSize>,
    states: States,
}

/// What the app wants, in points.
struct Points {
    /// The scale that the user chose, which decides how large a point is.
    fixed_scale: Option<Scale>,
    min_size: Vec2,
    /// The size to begin with. `None` once the compositor has named one that the window has
    /// while it is neither maximised nor tiled.
    size: Option<Vec2>,
}

pub(super) struct Surface {
    objects: Objects,
    scale: SurfaceScale,
    points: Points,
    size: LogicalSize,
    /// The size of the window while it is neither maximised nor tiled.
    floating_size: LogicalSize,
    /// The room that there is on the screen. `None` if the compositor does not say.
    bounds: Option<LogicalSize>,
    wish: Wish,
    states: States,
    /// The wishes that the next picture fulfils.
    unacknowledged: Option<Serial>,
    status: SurfaceStatus,
}

#[derive(Clone, Copy, Debug)]
struct SurfaceStatus {
    /// Whether the compositor has asked for a size. Before that, nothing may be shown.
    is_configured: bool,
    has_window_menu: bool,
}

impl Objects {
    fn new(globals: &Globals, options: &WindowOptions, queue: &QueueHandle<State>) -> Self {
        let surface = globals.compositor.create_surface(queue, ());
        let shell = globals.shell.get_xdg_surface(&surface, queue, ());
        let toplevel = shell.get_toplevel(queue, ());
        let viewport = globals.scaling.as_ref().map(|scaling| {
            let Scaling {
                fractions,
                viewports,
            } = scaling;
            fractions.get_fractional_scale(&surface, queue, ());
            viewports.get_viewport(&surface, queue, ())
        });
        let decoration = globals.decorations.as_ref().map(|manager| {
            let decoration = manager.get_toplevel_decoration(&toplevel, queue, ());
            decoration.set_mode(match options.decorations {
                Decorations::Client => Mode::ClientSide,
                Decorations::Server => Mode::ServerSide,
            });
            decoration
        });
        toplevel.set_app_id(options.app_id.clone());
        icon::show(globals, &toplevel, &options.icons, queue);
        if options.is_maximized {
            toplevel.set_maximized();
        }
        Self {
            surface,
            shell,
            toplevel,
            viewport,
            decoration,
        }
    }
}

impl Points {
    fn logical_size(&self, points: Vec2, scale: SurfaceScale) -> LogicalSize {
        let scale_of_points = self.fixed_scale.unwrap_or(scale.scale());
        scale.logical_size(points, scale_of_points)
    }
}

impl Surface {
    /// Create the window and ask the compositor for its size. It appears with its first
    /// picture.
    pub(super) fn new(
        globals: &Globals,
        options: &WindowOptions,
        queue: &QueueHandle<State>,
    ) -> Self {
        let objects = Objects::new(globals, options, queue);
        let scale = SurfaceScale::ONE;
        let points = Points {
            fixed_scale: options.fixed_scale(),
            min_size: options.min_size,
            size: Some(options.size),
        };
        let size = points.logical_size(options.size, scale);
        let window = Self {
            objects,
            scale,
            points,
            size,
            floating_size: size,
            bounds: None,
            wish: Wish::default(),
            states: States::default(),
            unacknowledged: None,
            status: SurfaceStatus {
                is_configured: false,
                has_window_menu: true,
            },
        };
        window.set_title(&options.title);
        window.send_min_size();
        window.objects.surface.commit();
        window
    }

    pub(super) fn wl_surface(&self) -> &WlSurface {
        &self.objects.surface
    }

    pub(super) fn scale(&self) -> SurfaceScale {
        self.scale
    }

    pub(super) fn pixel_size(&self) -> PixelSize {
        self.scale.pixel_size(self.size)
    }

    pub(super) fn states(&self) -> States {
        self.states
    }

    pub(super) fn is_configured(&self) -> bool {
        self.status.is_configured
    }

    pub(super) fn has_window_menu(&self) -> bool {
        self.status.has_window_menu
    }

    /// Whether the compositor waits for a picture that fulfils its wishes.
    pub(super) fn has_to_acknowledge(&self) -> bool {
        self.unacknowledged.is_some()
    }

    pub(super) fn set_title(&self, title: &str) {
        // The protocol ends a text at its first zero.
        let title = title.chars().filter(|character| *character != '\0');
        let title = title.take(LONGEST_TITLE).collect();
        self.objects.toplevel.set_title(title);
    }

    fn send_min_size(&self) {
        let min_size = self.points.min_size;
        let LogicalSize { width, height } = self.points.logical_size(min_size, self.scale);
        self.objects
            .toplevel
            .set_min_size(width.into(), height.into());
    }

    /// Take the scale that the compositor wants. Returns whether it is another one.
    pub(super) fn set_scale(&mut self, scale: SurfaceScale) -> bool {
        let is_new = scale != self.scale;
        if is_new {
            self.scale = scale;
            self.send_min_size();
            if let Some(size) = self.points.size {
                self.floating_size = self.points.logical_size(size, scale);
                self.stay_within_bounds();
                if self.states.is_floating() {
                    self.size = self.floating_size;
                }
            }
        }
        is_new
    }

    /// Make a size that the app chose fit on the screen. One from the compositor is that of
    /// the user.
    fn stay_within_bounds(&mut self) {
        if let Some(bounds) = self.bounds
            && self.points.size.is_some()
        {
            let least = self.points.logical_size(self.points.min_size, self.scale);
            self.floating_size = self.floating_size.smaller(bounds).larger(least);
        }
    }

    /// Commit what is attached, with the size that the window has now.
    pub(super) fn commit(&mut self) {
        let Objects {
            surface,
            shell,
            viewport,
            ..
        } = &self.objects;
        if let Some(Serial(serial)) = self.unacknowledged.take() {
            shell.ack_configure(serial);
        }
        match viewport {
            Some(viewport) => {
                viewport.set_destination(self.size.width.into(), self.size.height.into());
            }
            None => surface.set_buffer_scale(self.scale.whole()),
        }
        surface.commit();
    }

    pub(super) fn minimize(&self) {
        self.objects.toplevel.set_minimized();
    }

    pub(super) fn toggle_maximize(&self) {
        match self.states.is_maximized {
            true => self.objects.toplevel.unset_maximized(),
            false => self.objects.toplevel.set_maximized(),
        }
    }

    pub(super) fn begin_move(&self, seat: &WlSeat, Serial(serial): Serial) {
        self.objects.toplevel._move(seat, serial);
    }

    pub(super) fn begin_resize(&self, seat: &WlSeat, Serial(serial): Serial, edge: ResizeEdge) {
        self.objects.toplevel.resize(seat, serial, edge.into());
    }

    pub(super) fn show_window_menu(
        &self,
        seat: &WlSeat,
        Serial(serial): Serial,
        position: LogicalPosition,
    ) {
        let LogicalPosition { left, top } = position;
        self.objects
            .toplevel
            .show_window_menu(seat, serial, left, top);
    }

    /// Hide the window for good.
    pub(super) fn destroy(&self) {
        let Objects {
            surface,
            shell,
            toplevel,
            decoration,
            ..
        } = &self.objects;
        // Some compositors end the connection if the parts go in another order.
        decoration
            .iter()
            .for_each(ZxdgToplevelDecorationV1::destroy);
        toplevel.destroy();
        shell.destroy();
        surface.destroy();
    }

    /// Take the wishes of the compositor, which are complete now.
    fn configure(&mut self, serial: Serial) {
        let Wish { size, states } = self.wish;
        if let Some(size) = size.filter(|_| states.is_floating()) {
            self.floating_size = size;
            self.points.size = None;
        }
        self.stay_within_bounds();
        self.size = size.unwrap_or(self.floating_size);
        self.states = states;
        self.unacknowledged = Some(serial);
        self.status.is_configured = true;
    }
}

impl From<ResizeEdge> for xdg_toplevel::ResizeEdge {
    fn from(edge: ResizeEdge) -> Self {
        match edge {
            ResizeEdge::NorthWest => Self::TopLeft,
            ResizeEdge::North => Self::Top,
            ResizeEdge::NorthEast => Self::TopRight,
            ResizeEdge::East => Self::Right,
            ResizeEdge::SouthEast => Self::BottomRight,
            ResizeEdge::South => Self::Bottom,
            ResizeEdge::SouthWest => Self::BottomLeft,
            ResizeEdge::West => Self::Left,
        }
    }
}

impl State {
    /// Take another scale of the window, and have everything drawn again.
    pub(super) fn rescale(&mut self, scale: SurfaceScale) {
        if self.surface.set_scale(scale) {
            if let Some(pointer) = &mut self.seat.pointer {
                pointer.set_scale(scale);
            }
            self.events.push_back(WindowEvent::DesktopChanged);
            self.events.push_back(WindowEvent::StateChanged);
        }
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        _: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            state.surface.configure(Serial(serial));
            state.events.push_back(WindowEvent::StateChanged);
            state.update_focus();
        }
    }
}

impl Dispatch<XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                state.surface.wish = Wish {
                    size: LogicalSize::new(width, height),
                    states: States::parse(&states),
                };
            }
            xdg_toplevel::Event::ConfigureBounds { width, height } => {
                state.surface.bounds = LogicalSize::new(width, height);
            }
            xdg_toplevel::Event::Close => state.events.push_back(WindowEvent::CloseRequested),
            xdg_toplevel::Event::WmCapabilities { capabilities } => {
                state.surface.status.has_window_menu = has_window_menu(&capabilities);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_surface::Event::Enter { output } => state.outputs.entered(&output),
            wl_surface::Event::Leave { output } => state.outputs.left(&output),
            wl_surface::Event::PreferredBufferScale { factor } => {
                state.outputs.prefer_factor(factor);
            }
            _ => return,
        }
        state.outputs_changed();
    }
}

impl Dispatch<WpFractionalScaleV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Some(scale) = SurfaceScale::from_parts(scale)
        {
            state.rescale(scale);
        }
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: WpFractionalScaleManagerV1);
delegate_noop!(State: WpViewporter);
delegate_noop!(State: WpViewport);
delegate_noop!(State: ZxdgDecorationManagerV1);
delegate_noop!(State: ignore ZxdgToplevelDecorationV1);
