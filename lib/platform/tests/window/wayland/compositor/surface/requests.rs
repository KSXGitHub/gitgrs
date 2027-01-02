//! What windows ask of the compositor.

use super::{TestSurface, Wish};
use crate::wayland::compositor::State;
use wayland_protocols::{
    wp::{
        fractional_scale::v1::server::{
            wp_fractional_scale_manager_v1::{self, WpFractionalScaleManagerV1},
            wp_fractional_scale_v1::{self, WpFractionalScaleV1},
        },
        viewporter::server::{
            wp_viewport::{self, WpViewport},
            wp_viewporter::{self, WpViewporter},
        },
    },
    xdg::{
        decoration::zv1::server::{
            zxdg_decoration_manager_v1::{self, ZxdgDecorationManagerV1},
            zxdg_toplevel_decoration_v1::{self, ZxdgToplevelDecorationV1},
        },
        shell::server::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::{self, XdgToplevel},
            xdg_wm_base::{self, XdgWmBase},
        },
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource, WEnum,
    protocol::{
        wl_callback::{self, WlCallback},
        wl_compositor::{self, WlCompositor},
        wl_surface::{self, WlSurface},
    },
};

type Init<'init, 'data> = &'init mut DataInit<'data, State>;

/// Hands the requests of an object to a method, with what belongs to the object.
macro_rules! hand_over {
    ($($interface:ty, $request:ty, $data:ty => $method:ident;)+) => {$(
        impl Dispatch<$interface, $data> for State {
            fn request(
                state: &mut Self,
                _: &Client,
                _: &$interface,
                request: $request,
                data: &$data,
                _: &DisplayHandle,
                init: &mut DataInit<'_, Self>,
            ) {
                state.$method(request, data, init);
            }
        }
    )+};
}

hand_over!(
    WlCompositor, wl_compositor::Request, () => compositor_asked;
    WlCallback, wl_callback::Request, () => callback_asked;
    XdgWmBase, xdg_wm_base::Request, () => shell_asked;
    XdgSurface, xdg_surface::Request, WlSurface => shell_surface_asked;
    XdgToplevel, xdg_toplevel::Request, WlSurface => toplevel_asked;
    WpFractionalScaleManagerV1, wp_fractional_scale_manager_v1::Request, () => scaling_asked;
    WpFractionalScaleV1, wp_fractional_scale_v1::Request, () => scale_asked;
    WpViewporter, wp_viewporter::Request, () => viewports_asked;
    WpViewport, wp_viewport::Request, WlSurface => viewport_asked;
    ZxdgDecorationManagerV1, zxdg_decoration_manager_v1::Request, () => decorations_asked;
    ZxdgToplevelDecorationV1, zxdg_toplevel_decoration_v1::Request, WlSurface => decoration_asked;
);

impl Dispatch<WlSurface, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        surface: &WlSurface,
        request: wl_surface::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let known = state.surface_of(surface);
        match request {
            wl_surface::Request::Attach { buffer, .. } => known.pending.buffer = buffer,
            wl_surface::Request::DamageBuffer {
                x,
                y,
                width,
                height,
            } => known.pending.damage.push([x, y, width, height]),
            wl_surface::Request::Frame { callback } => {
                known.pending.callbacks.push(init.init(callback, ()));
            }
            wl_surface::Request::SetBufferScale { scale } => known.description.buffer_scale = scale,
            wl_surface::Request::Commit => state.commit(surface),
            wl_surface::Request::Destroy => {
                state.surfaces.retain(|known| known.surface != *surface);
            }
            _ => {}
        }
    }
}

impl State {
    fn compositor_asked(&mut self, request: wl_compositor::Request, (): &(), init: Init<'_, '_>) {
        if let wl_compositor::Request::CreateSurface { id } = request {
            let surface = init.init(id, ());
            self.surfaces.push(TestSurface::new(surface));
        }
    }

    #[expect(clippy::unused_self, reason = "the others need it")]
    fn callback_asked(&mut self, _: wl_callback::Request, (): &(), _: Init<'_, '_>) {}

    fn shell_asked(&mut self, request: xdg_wm_base::Request, (): &(), init: Init<'_, '_>) {
        match request {
            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                let shell = init.init(id, surface.clone());
                self.surface_of(&surface).shell = Some(shell);
            }
            xdg_wm_base::Request::Pong { serial } => self.connections.answered.push(serial),
            _ => {}
        }
    }

    fn shell_surface_asked(
        &mut self,
        request: xdg_surface::Request,
        surface: &WlSurface,
        init: Init<'_, '_>,
    ) {
        match request {
            xdg_surface::Request::GetToplevel { id } => {
                let toplevel = init.init(id, surface.clone());
                self.surface_of(surface).toplevel = Some(toplevel);
            }
            xdg_surface::Request::AckConfigure { serial } => {
                let configure = &mut self.surface_of(surface).configure;
                let is_known = configure.unacknowledged.contains(&serial);
                configure.unacknowledged.retain(|later| *later > serial);
                configure.is_acknowledged = true;
                if !is_known {
                    self.fault(format!("there is no size {serial} to acknowledge"));
                }
            }
            _ => {}
        }
    }

    fn toplevel_asked(
        &mut self,
        request: xdg_toplevel::Request,
        surface: &WlSurface,
        _: Init<'_, '_>,
    ) {
        let known = self.surface_of(surface);
        if let xdg_toplevel::Request::Destroy = request {
            let decoration = known.description.decoration_object.as_ref();
            if decoration.is_some_and(Resource::is_alive) {
                self.fault("a window that ends before its decoration");
            }
            return;
        }
        let description = &mut known.description;
        let wish = match request {
            xdg_toplevel::Request::SetTitle { title } => return description.title = title,
            xdg_toplevel::Request::SetAppId { app_id } => return description.app_id = app_id,
            xdg_toplevel::Request::SetMinSize { width, height } => {
                return description.min_size = (width, height);
            }
            xdg_toplevel::Request::SetMaximized => Wish::Maximized(true),
            xdg_toplevel::Request::UnsetMaximized => Wish::Maximized(false),
            xdg_toplevel::Request::SetMinimized => Wish::Minimized,
            xdg_toplevel::Request::Move { serial, .. } => Wish::Move(serial),
            xdg_toplevel::Request::Resize {
                serial,
                edges: WEnum::Value(edges),
                ..
            } => Wish::Resize(serial, edges),
            xdg_toplevel::Request::ShowWindowMenu { serial, x, y, .. } => {
                Wish::Menu(serial, (x, y))
            }
            _ => return,
        };
        known.wishes.push(wish);
    }

    fn scaling_asked(
        &mut self,
        request: wp_fractional_scale_manager_v1::Request,
        (): &(),
        init: Init<'_, '_>,
    ) {
        if let wp_fractional_scale_manager_v1::Request::GetFractionalScale { id, surface } = request
        {
            let fraction = init.init(id, ());
            fraction.preferred_scale(self.behaviour.scale);
            self.surface_of(&surface).fraction = Some(fraction);
        }
    }

    #[expect(clippy::unused_self, reason = "the others need it")]
    fn scale_asked(&mut self, _: wp_fractional_scale_v1::Request, (): &(), _: Init<'_, '_>) {}

    #[expect(clippy::unused_self, reason = "the others need it")]
    fn viewports_asked(&mut self, request: wp_viewporter::Request, (): &(), init: Init<'_, '_>) {
        if let wp_viewporter::Request::GetViewport { id, surface } = request {
            init.init(id, surface);
        }
    }

    fn viewport_asked(
        &mut self,
        request: wp_viewport::Request,
        surface: &WlSurface,
        _: Init<'_, '_>,
    ) {
        if let wp_viewport::Request::SetDestination { width, height } = request {
            self.surface_of(surface).description.destination = Some((width, height));
        }
    }

    fn decorations_asked(
        &mut self,
        request: zxdg_decoration_manager_v1::Request,
        (): &(),
        init: Init<'_, '_>,
    ) {
        if let zxdg_decoration_manager_v1::Request::GetToplevelDecoration { id, toplevel } = request
        {
            let surface = toplevel.data::<WlSurface>().unwrap();
            let decoration = init.init(id, surface.clone());
            self.surface_of(surface).description.decoration_object = Some(decoration);
        }
    }

    fn decoration_asked(
        &mut self,
        request: zxdg_toplevel_decoration_v1::Request,
        surface: &WlSurface,
        _: Init<'_, '_>,
    ) {
        if let zxdg_toplevel_decoration_v1::Request::SetMode {
            mode: WEnum::Value(mode),
        } = request
        {
            self.surface_of(surface).description.decoration = Some(mode);
        }
    }
}
