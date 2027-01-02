//! The clipboard and the primary selection, between windows and with programs that a test
//! plays itself.

use super::State;
use std::os::fd::{AsFd, OwnedFd};
use wayland_protocols::wp::primary_selection::zv1::server::{
    zwp_primary_selection_device_manager_v1::{self, ZwpPrimarySelectionDeviceManagerV1},
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
    zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{self, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_data_source::{self, WlDataSource},
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Clipboard,
    Primary,
}

enum Device {
    Clipboard(WlDataDevice),
    Primary(ZwpPrimarySelectionDeviceV1),
}

impl Device {
    /// Tell a window of something that has these types, before it learns what that is.
    fn announce(&self, handle: &DisplayHandle, types: &[String]) -> Offer {
        match self {
            Self::Clipboard(device) => {
                let client = device.client().unwrap();
                let offer: WlDataOffer = client
                    .create_resource::<_, _, State>(handle, device.version(), Kind::Clipboard)
                    .unwrap();
                device.data_offer(&offer);
                types.iter().for_each(|name| offer.offer(name.clone()));
                Offer::Clipboard(offer)
            }
            Self::Primary(device) => {
                let client = device.client().unwrap();
                let offer: ZwpPrimarySelectionOfferV1 = client
                    .create_resource::<_, _, State>(handle, device.version(), Kind::Primary)
                    .unwrap();
                device.data_offer(&offer);
                types.iter().for_each(|name| offer.offer(name.clone()));
                Offer::Primary(offer)
            }
        }
    }
}

#[derive(Clone, PartialEq)]
enum Source {
    Clipboard(WlDataSource),
    Primary(ZwpPrimarySelectionSourceV1),
}

enum Offer {
    Clipboard(WlDataOffer),
    Primary(ZwpPrimarySelectionOfferV1),
}

impl Offer {
    fn is_alive(&self) -> bool {
        match self {
            Self::Clipboard(offer) => offer.is_alive(),
            Self::Primary(offer) => offer.is_alive(),
        }
    }
}

/// One of the two selections.
#[derive(Default)]
pub(crate) struct Selected {
    devices: Vec<Device>,
    /// The types that each source has offered.
    sources: Vec<(Source, Vec<String>)>,
    /// What offers the text. `None` if it is the test.
    source: Option<Source>,
    /// The serial that the last window named.
    pub(crate) serial: Option<u32>,
    /// What windows have been told of as something to paste, or as something that is dragged.
    offers: Vec<Offer>,
    /// What the test was asked for: a type, and where the text goes.
    pub(crate) asked: Vec<(String, OwnedFd)>,
}

#[derive(Default)]
pub(crate) struct Selections {
    clipboard: Selected,
    primary: Selected,
}

impl Source {
    fn send(&self, name: String, pipe: &OwnedFd) {
        match self {
            Self::Clipboard(source) => source.send(name, pipe.as_fd()),
            Self::Primary(source) => source.send(name, pipe.as_fd()),
        }
    }

    fn cancel(&self) {
        match self {
            Self::Clipboard(source) => source.cancelled(),
            Self::Primary(source) => source.cancelled(),
        }
    }
}

impl Selected {
    /// How many texts windows offer, or have offered without saying that it is over.
    pub(crate) fn source_count(&self) -> usize {
        self.sources.len()
    }

    /// How many offers windows have not given back.
    pub(crate) fn offer_count(&self) -> usize {
        self.offers.iter().filter(|offer| offer.is_alive()).count()
    }

    /// How many windows are told of the selection.
    pub(crate) fn device_count(&self) -> usize {
        self.devices.len()
    }
}

impl State {
    pub(crate) fn selected(&mut self, kind: Kind) -> &mut Selected {
        match kind {
            Kind::Clipboard => &mut self.selections.clipboard,
            Kind::Primary => &mut self.selections.primary,
        }
    }

    /// Offer a text as another program, which answers through `Selected::asked`.
    pub(crate) fn offer_types(&mut self, kind: Kind, types: &[&str]) {
        let types: Vec<_> = types.iter().map(ToString::to_string).collect();
        self.replace(kind, None, &types);
    }

    /// Have nothing to paste, as when the program that offered it is gone.
    pub(crate) fn offer_nothing(&mut self, kind: Kind) {
        for device in &self.selected(kind).devices {
            match device {
                Device::Clipboard(device) => device.selection(None),
                Device::Primary(device) => device.selection(None),
            }
        }
    }

    /// Ask for the text of a window as another program.
    pub(crate) fn ask_window(&mut self, kind: Kind, name: &str, pipe: &OwnedFd) {
        let source = self.selected(kind).source.as_ref();
        source.unwrap().send(name.to_owned(), pipe);
    }

    /// The types that a window offers. `None` if none does.
    pub(crate) fn offered(&mut self, kind: Kind) -> Option<Vec<String>> {
        let selected = self.selected(kind);
        let source = selected.source.clone()?;
        let mut sources = selected.sources.iter();
        sources
            .find(|(known, _)| *known == source)
            .map(|(_, types)| types.clone())
    }

    fn replace(&mut self, kind: Kind, source: Option<Source>, types: &[String]) {
        let before = std::mem::replace(&mut self.selected(kind).source, source);
        before.iter().for_each(Source::cancel);
        let handle = self.handle.clone();
        let selected = self.selected(kind);
        for device in &selected.devices {
            let offer = device.announce(&handle, types);
            match (device, &offer) {
                (Device::Clipboard(device), Offer::Clipboard(offer)) => {
                    device.selection(Some(offer));
                }
                (Device::Primary(device), Offer::Primary(offer)) => device.selection(Some(offer)),
                _ => {}
            }
            selected.offers.push(offer);
        }
    }

    /// Drag a text of another program over the window.
    pub(crate) fn drag_over(&mut self, types: &[&str]) {
        let types: Vec<_> = types.iter().map(ToString::to_string).collect();
        let serial = self.next_serial();
        let surface = self.window().surface.clone();
        let handle = self.handle.clone();
        let selected = self.selected(Kind::Clipboard);
        for device in &selected.devices {
            let offer = device.announce(&handle, &types);
            if let (Device::Clipboard(device), Offer::Clipboard(offer)) = (device, &offer) {
                device.enter(serial, &surface, 30.0, 40.0, Some(offer));
            }
            selected.offers.push(offer);
        }
    }

    fn set_selection(&mut self, kind: Kind, source: Option<Source>, serial: u32) {
        let selected = self.selected(kind);
        selected.serial = Some(serial);
        let mut sources = selected.sources.iter();
        let types = sources.find(|(known, _)| Some(known) == source.as_ref());
        let types = types.map_or_default(|(_, types)| types.clone());
        self.replace(kind, source, &types);
    }

    fn receive(&mut self, kind: Kind, name: String, pipe: OwnedFd) {
        let selected = self.selected(kind);
        match &selected.source {
            Some(source) => source.send(name, &pipe),
            None => selected.asked.push((name, pipe)),
        }
    }

    fn add_type(&mut self, kind: Kind, source: &Source, name: String) {
        let sources = self.selected(kind).sources.iter_mut();
        sources
            .filter(|(known, _)| known == source)
            .for_each(|(_, types)| types.push(name.clone()));
    }

    fn remove_source(&mut self, kind: Kind, source: &Source) {
        let selected = self.selected(kind);
        selected.sources.retain(|(known, _)| known != source);
        if selected.source.as_ref() == Some(source) {
            selected.source = None;
        }
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let selected = state.selected(Kind::Clipboard);
        match request {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                let source = Source::Clipboard(init.init(id, ()));
                selected.sources.push((source, Vec::new()));
            }
            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                let device = Device::Clipboard(init.init(id, ()));
                selected.devices.push(device);
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceManagerV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpPrimarySelectionDeviceManagerV1,
        request: zwp_primary_selection_device_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let selected = state.selected(Kind::Primary);
        match request {
            zwp_primary_selection_device_manager_v1::Request::CreateSource { id } => {
                let source = Source::Primary(init.init(id, ()));
                selected.sources.push((source, Vec::new()));
            }
            zwp_primary_selection_device_manager_v1::Request::GetDevice { id, .. } => {
                let device = Device::Primary(init.init(id, ()));
                selected.devices.push(device);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlDataDevice,
        request: wl_data_device::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_data_device::Request::SetSelection { source, serial } = request {
            state.set_selection(Kind::Clipboard, source.map(Source::Clipboard), serial);
        }
    }

    fn destroyed(
        state: &mut Self,
        _: wayland_server::backend::ClientId,
        gone: &WlDataDevice,
        (): &(),
    ) {
        let devices = &mut state.selected(Kind::Clipboard).devices;
        devices.retain(|device| !matches!(device, Device::Clipboard(known) if known == gone));
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpPrimarySelectionDeviceV1,
        request: zwp_primary_selection_device_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwp_primary_selection_device_v1::Request::SetSelection { source, serial } = request {
            state.set_selection(Kind::Primary, source.map(Source::Primary), serial);
        }
    }

    fn destroyed(
        state: &mut Self,
        _: wayland_server::backend::ClientId,
        gone: &ZwpPrimarySelectionDeviceV1,
        (): &(),
    ) {
        let devices = &mut state.selected(Kind::Primary).devices;
        devices.retain(|device| !matches!(device, Device::Primary(known) if known == gone));
    }
}

impl Dispatch<WlDataSource, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        source: &WlDataSource,
        request: wl_data_source::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let source = Source::Clipboard(source.clone());
        match request {
            wl_data_source::Request::Offer { mime_type } => {
                state.add_type(Kind::Clipboard, &source, mime_type);
            }
            wl_data_source::Request::Destroy => state.remove_source(Kind::Clipboard, &source),
            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        source: &ZwpPrimarySelectionSourceV1,
        request: zwp_primary_selection_source_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let source = Source::Primary(source.clone());
        match request {
            zwp_primary_selection_source_v1::Request::Offer { mime_type } => {
                state.add_type(Kind::Primary, &source, mime_type);
            }
            zwp_primary_selection_source_v1::Request::Destroy => {
                state.remove_source(Kind::Primary, &source);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataOffer, Kind> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlDataOffer,
        request: wl_data_offer::Request,
        kind: &Kind,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_data_offer::Request::Receive { mime_type, fd } = request {
            state.receive(*kind, mime_type, fd);
        }
    }
}

impl Dispatch<ZwpPrimarySelectionOfferV1, Kind> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpPrimarySelectionOfferV1,
        request: zwp_primary_selection_offer_v1::Request,
        kind: &Kind,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Request::Receive { mime_type, fd } = request {
            state.receive(*kind, mime_type, fd);
        }
    }
}
