use super::State;
use std::{collections::VecDeque, thread::sleep, time::Duration};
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
    backend::GlobalId,
    protocol::{
        wl_compositor::WlCompositor,
        wl_data_device_manager::WlDataDeviceManager,
        wl_output::{self, Mode, WlOutput},
        wl_seat::{self, WlSeat},
        wl_shm::{Format, WlShm},
    },
};

/// What can be plugged in and taken away.
#[derive(Default)]
pub(crate) struct Plugged {
    seats: VecDeque<GlobalId>,
    output: Option<GlobalId>,
    /// The monitors as the windows know them.
    pub(crate) outputs: Vec<WlOutput>,
}

impl State {
    pub(super) fn offer_globals(&mut self) {
        self.offer::<WlCompositor>(6);
        self.offer::<WlShm>(1);
        self.plug_output();
        self.plug_seat();
        self.offer::<XdgWmBase>(6);
        self.offer::<WpFractionalScaleManagerV1>(1);
        self.offer::<WpViewporter>(1);
        self.offer::<ZxdgDecorationManagerV1>(1);
        self.offer::<WpCursorShapeManagerV1>(1);
        self.offer::<WlDataDeviceManager>(3);
        self.offer::<ZwpPrimarySelectionDeviceManagerV1>(1);
        self.offer::<ZwpTextInputManagerV3>(1);
        self.offer::<XdgActivationV1>(1);
        self.offer::<ZxdgExporterV2>(1);
        self.offer::<XdgToplevelIconManagerV1>(1);
    }

    fn offer<Interface>(&self, version: u32) -> Option<GlobalId>
    where
        Interface: Resource + 'static,
        Self: GlobalDispatch<Interface, ()>,
    {
        let is_missing = self
            .behaviour
            .missing
            .contains(&Interface::interface().name);
        (!is_missing).then(|| self.handle.create_global::<Self, Interface, _>(version, ()))
    }

    /// Plug the devices of a user in.
    pub(crate) fn plug_seat(&mut self) {
        let seat = self.offer::<WlSeat>(9);
        self.devices.plugged.seats.extend(seat);
    }

    /// Take away the devices of the user who came first.
    pub(crate) fn unplug_seat(&mut self) {
        let seat = self.devices.plugged.seats.pop_front().unwrap();
        self.devices.pointer = None;
        self.devices.keyboard = None;
        self.handle.disable_global::<Self>(seat);
    }

    pub(crate) fn plug_output(&mut self) {
        self.devices.plugged.output = self.offer::<WlOutput>(4);
    }

    pub(crate) fn unplug_output(&mut self) {
        let output = self.devices.plugged.output.take().unwrap();
        self.handle.disable_global::<Self>(output);
    }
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

impl GlobalDispatch<XdgWmBase, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<XdgWmBase>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        state.connections.shell = Some(init.init(resource, ()));
        if state.behaviour.falls_silent {
            sleep(Duration::from_millis(500));
        }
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
        output.mode(Mode::Current, 1366, 960, state.behaviour.refresh_rate);
        // Older compositors also name the modes that the monitor is not in.
        output.mode(Mode::Preferred, 1920, 1080, 240_000);
        output.scale(i32::try_from(state.behaviour.scale.div_ceil(120)).unwrap());
        output.done();
        state.devices.plugged.outputs.push(output);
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
