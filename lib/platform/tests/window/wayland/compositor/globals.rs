use super::{Behaviour, State};
use wayland_protocols::{
    wp::{
        cursor_shape::v1::server::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        fractional_scale::v1::server::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        primary_selection::zv1::server::zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
        text_input::zv3::server::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        viewporter::server::wp_viewporter::WpViewporter,
    },
    xdg::{
        activation::v1::server::xdg_activation_v1::XdgActivationV1,
        decoration::zv1::server::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
        foreign::zv2::server::zxdg_exporter_v2::ZxdgExporterV2,
        shell::server::xdg_wm_base::XdgWmBase,
        toplevel_icon::v1::server::xdg_toplevel_icon_manager_v1::XdgToplevelIconManagerV1,
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::{
        wl_compositor::WlCompositor,
        wl_data_device_manager::WlDataDeviceManager,
        wl_output::{self, Mode, WlOutput},
        wl_seat::{self, WlSeat},
        wl_shm::{Format, WlShm},
    },
};

/// The rate of the monitor, in thousandths of a hertz.
const REFRESH_RATE: i32 = 120_000;

pub(super) fn offer(display: &DisplayHandle, behaviour: &Behaviour) {
    fn offer_one<Interface>(display: &DisplayHandle, behaviour: &Behaviour, version: u32)
    where
        Interface: Resource + 'static,
        State: GlobalDispatch<Interface, ()>,
    {
        if !behaviour.missing.contains(&Interface::interface().name) {
            display.create_global::<State, Interface, _>(version, ());
        }
    }
    offer_one::<WlCompositor>(display, behaviour, 6);
    offer_one::<WlShm>(display, behaviour, 1);
    offer_one::<WlOutput>(display, behaviour, 4);
    offer_one::<WlSeat>(display, behaviour, 9);
    offer_one::<XdgWmBase>(display, behaviour, 6);
    offer_one::<WpFractionalScaleManagerV1>(display, behaviour, 1);
    offer_one::<WpViewporter>(display, behaviour, 1);
    offer_one::<ZxdgDecorationManagerV1>(display, behaviour, 1);
    offer_one::<WpCursorShapeManagerV1>(display, behaviour, 1);
    offer_one::<WlDataDeviceManager>(display, behaviour, 3);
    offer_one::<ZwpPrimarySelectionDeviceManagerV1>(display, behaviour, 1);
    offer_one::<ZwpTextInputManagerV3>(display, behaviour, 1);
    offer_one::<XdgActivationV1>(display, behaviour, 1);
    offer_one::<ZxdgExporterV2>(display, behaviour, 1);
    offer_one::<XdgToplevelIconManagerV1>(display, behaviour, 1);
}

/// Binds an interface that says nothing at first.
macro_rules! bind_quietly {
    ($($interface:ty),+ $(,)?) => {$(
        impl GlobalDispatch<$interface, ()> for State {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                resource: New<$interface>,
                (): &(),
                init: &mut DataInit<'_, Self>,
            ) {
                init.init(resource, ());
            }
        }
    )+};
}

bind_quietly!(
    WlCompositor,
    WlDataDeviceManager,
    WpCursorShapeManagerV1,
    WpFractionalScaleManagerV1,
    WpViewporter,
    XdgActivationV1,
    XdgToplevelIconManagerV1,
    XdgWmBase,
    ZwpPrimarySelectionDeviceManagerV1,
    ZwpTextInputManagerV3,
    ZxdgDecorationManagerV1,
    ZxdgExporterV2,
);

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlShm>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ()).format(Format::Xrgb8888);
    }
}

impl GlobalDispatch<WlOutput, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlOutput>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(resource, ());
        output.mode(Mode::Current, 1366, 960, REFRESH_RATE);
        output.scale(i32::try_from(state.behaviour.scale.div_ceil(120)).unwrap());
        output.done();
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlSeat>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let seat = init.init(resource, ());
        seat.capabilities(state.devices.capabilities());
        state.devices.seats.push(seat);
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlSeat,
        request: wl_seat::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_seat::Request::GetPointer { id } => state.add_pointer(init.init(id, ())),
            wl_seat::Request::GetKeyboard { id } => state.add_keyboard(init.init(id, ())),
            wl_seat::Request::GetTouch { id } => state.devices.touch = Some(init.init(id, ())),
            _ => {}
        }
    }
}
