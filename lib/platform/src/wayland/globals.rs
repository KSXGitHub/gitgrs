use super::{State, clipboard::Managers};
use crate::error::PlatformError;
use wayland_client::{
    Dispatch, Proxy, QueueHandle,
    globals::GlobalList,
    protocol::{wl_compositor::WlCompositor, wl_shm::WlShm},
};
use wayland_protocols::{
    wp::{
        cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        viewporter::client::wp_viewporter::WpViewporter,
    },
    xdg::{
        activation::v1::client::xdg_activation_v1::XdgActivationV1,
        decoration::zv1::client::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
        foreign::zv2::client::zxdg_exporter_v2::ZxdgExporterV2,
        shell::client::xdg_wm_base::XdgWmBase,
        toplevel_icon::v1::client::xdg_toplevel_icon_manager_v1::XdgToplevelIconManagerV1,
    },
};

/// What the compositor can do, apart from what comes and goes.
pub(super) struct Globals {
    pub(super) compositor: WlCompositor,
    pub(super) memory: WlShm,
    pub(super) shell: XdgWmBase,
    /// `None` where windows have a whole number for a scale.
    pub(super) scaling: Option<Scaling>,
    pub(super) decorations: Option<ZxdgDecorationManagerV1>,
    pub(super) cursors: Option<WpCursorShapeManagerV1>,
    pub(super) viewports: Option<WpViewporter>,
    pub(super) clipboards: Managers,
    pub(super) text_inputs: Option<ZwpTextInputManagerV3>,
    pub(super) desktop: Desktop,
}

/// How a window takes part in the desktop.
pub(super) struct Desktop {
    pub(super) activation: Option<XdgActivationV1>,
    pub(super) exporter: Option<ZxdgExporterV2>,
    pub(super) icons: Option<XdgToplevelIconManagerV1>,
}

/// The two protocols that a scale such as 1.25 takes.
pub(super) struct Scaling {
    pub(super) fractions: WpFractionalScaleManagerV1,
    pub(super) viewports: WpViewporter,
}

impl Globals {
    pub(super) fn bind(
        list: &GlobalList,
        queue: &QueueHandle<State>,
    ) -> Result<Self, PlatformError> {
        let fractions = optional(list, queue);
        let viewports: Option<WpViewporter> = optional(list, queue);
        let scaling = fractions.zip(viewports.clone());
        Ok(Self {
            // `damage_buffer` came with version 4.
            compositor: required(list, queue, 4, 6)?,
            memory: required(list, queue, 1, 1)?,
            shell: required(list, queue, 1, 6)?,
            scaling: scaling.map(|(fractions, viewports)| Scaling {
                fractions,
                viewports,
            }),
            decorations: optional(list, queue),
            cursors: optional(list, queue),
            viewports,
            clipboards: Managers {
                clipboard: list.bind(queue, 1..=3, ()).ok(),
                primary: optional(list, queue),
            },
            text_inputs: optional(list, queue),
            desktop: Desktop {
                activation: optional(list, queue),
                exporter: optional(list, queue),
                icons: optional(list, queue),
            },
        })
    }
}

fn required<Interface>(
    list: &GlobalList,
    queue: &QueueHandle<State>,
    least: u32,
    most: u32,
) -> Result<Interface, PlatformError>
where
    Interface: Proxy + 'static,
    State: Dispatch<Interface, ()>,
{
    let missing = |_| PlatformError::MissingProtocol(Interface::interface().name);
    list.bind(queue, least..=most, ()).map_err(missing)
}

fn optional<Interface>(list: &GlobalList, queue: &QueueHandle<State>) -> Option<Interface>
where
    Interface: Proxy + 'static,
    State: Dispatch<Interface, ()>,
{
    list.bind(queue, 1..=1, ()).ok()
}
