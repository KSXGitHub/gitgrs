//! What a window asks of the desktop: to come to the front, a name and an icon.

use super::State;
use wayland_protocols::xdg::{
    activation::v1::server::{
        xdg_activation_token_v1::{self, XdgActivationTokenV1},
        xdg_activation_v1::{self, XdgActivationV1},
    },
    foreign::zv2::server::{
        zxdg_exported_v2::{self, ZxdgExportedV2},
        zxdg_exporter_v2::{self, ZxdgExporterV2},
    },
    toplevel_icon::v1::server::{
        xdg_toplevel_icon_manager_v1::{self, XdgToplevelIconManagerV1},
        xdg_toplevel_icon_v1::{self, XdgToplevelIconV1},
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource,
    protocol::{wl_buffer::WlBuffer, wl_surface::WlSurface},
};

/// The name of a window for other programs.
pub(crate) const EXPORTED: &str = "window-of-the-tests";

/// What a window says when it asks for a token.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TokenRequest {
    pub(crate) serial: Option<u32>,
    pub(crate) surface: Option<WlSurface>,
}

#[derive(Default)]
pub(crate) struct Desktop {
    pub(crate) token_requests: Vec<TokenRequest>,
    pending: TokenRequest,
    /// The tokens that windows came to the front with, and which windows.
    pub(crate) activated: Vec<(String, WlSurface)>,
    icon: Vec<WlBuffer>,
    /// The pictures of the icon that the window has.
    pub(crate) shown_icon: Vec<WlBuffer>,
}

impl Dispatch<XdgActivationV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &XdgActivationV1,
        request: xdg_activation_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_activation_v1::Request::GetActivationToken { id } => {
                init.init(id, ());
            }
            xdg_activation_v1::Request::Activate { token, surface } => {
                state.desktop.activated.push((token, surface));
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgActivationTokenV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        token: &XdgActivationTokenV1,
        request: xdg_activation_token_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let desktop = &mut state.desktop;
        match request {
            xdg_activation_token_v1::Request::SetSerial { serial, .. } => {
                desktop.pending.serial = Some(serial);
            }
            xdg_activation_token_v1::Request::SetSurface { surface } => {
                desktop.pending.surface = Some(surface);
            }
            xdg_activation_token_v1::Request::Commit => {
                let request = std::mem::take(&mut desktop.pending);
                desktop.token_requests.push(request);
                token.done(format!("token {}", desktop.token_requests.len()));
            }
            _ => {}
        }
    }
}

impl Dispatch<ZxdgExporterV2, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZxdgExporterV2,
        request: zxdg_exporter_v2::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zxdg_exporter_v2::Request::ExportToplevel { id, .. } = request {
            init.init(id, ()).handle(EXPORTED.to_owned());
        }
    }
}

impl Dispatch<ZxdgExportedV2, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZxdgExportedV2,
        _: zxdg_exported_v2::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<XdgToplevelIconManagerV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &XdgToplevelIconManagerV1,
        request: xdg_toplevel_icon_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_toplevel_icon_manager_v1::Request::CreateIcon { id } => {
                init.init(id, ());
            }
            xdg_toplevel_icon_manager_v1::Request::SetIcon { .. } => {
                state.desktop.shown_icon = std::mem::take(&mut state.desktop.icon);
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgToplevelIconV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &XdgToplevelIconV1,
        request: xdg_toplevel_icon_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let xdg_toplevel_icon_v1::Request::AddBuffer { buffer, .. } = request {
            assert!(buffer.is_alive());
            state.desktop.icon.push(buffer);
        }
    }
}
