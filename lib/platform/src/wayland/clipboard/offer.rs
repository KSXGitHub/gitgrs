//! The clipboard and the primary selection have a protocol each, and the two say the same.

use crate::{
    clipboard::{Selection, TextTarget},
    wayland::{State, serial::Serial},
};
use std::{
    os::fd::BorrowedFd,
    sync::{Arc, Mutex, PoisonError},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::ObjectData,
    delegate_noop,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::WlDataDeviceManager,
        wl_data_offer::{self, WlDataOffer},
        wl_data_source::{self, WlDataSource},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::wp::primary_selection::zv1::client::{
    zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
    zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
};

/// What the compositor can pass on. `None` is what it cannot.
#[derive(Default)]
pub(in crate::wayland) struct Managers {
    pub(in crate::wayland) clipboard: Option<WlDataDeviceManager>,
    pub(in crate::wayland) primary: Option<ZwpPrimarySelectionDeviceManagerV1>,
}

impl Managers {
    pub(super) fn source(
        &self,
        selection: Selection,
        queue: &QueueHandle<State>,
    ) -> Option<Source> {
        Some(match selection {
            Selection::Clipboard => {
                Source::Clipboard(self.clipboard.as_ref()?.create_data_source(queue, ()))
            }
            Selection::Primary => Source::Primary(self.primary.as_ref()?.create_source(queue, ())),
        })
    }

    /// The devices of a user, for the clipboard and for the primary selection.
    pub(in crate::wayland) fn devices(
        &self,
        seat: &WlSeat,
        queue: &QueueHandle<State>,
    ) -> [Option<Device>; 2] {
        let clipboard = self.clipboard.iter();
        let clipboard = clipboard.map(|manager| manager.get_data_device(seat, queue, ()));
        let primary = self.primary.iter();
        let primary = primary.map(|manager| manager.get_device(seat, queue, ()));
        [
            clipboard.map(Device::Clipboard).next(),
            primary.map(Device::Primary).next(),
        ]
    }
}

pub(in crate::wayland) enum Device {
    Clipboard(WlDataDevice),
    Primary(ZwpPrimarySelectionDeviceV1),
}

impl Device {
    pub(super) fn select(&self, source: &Source, Serial(cause): Serial) {
        match (self, source) {
            (Self::Clipboard(device), Source::Clipboard(source)) => {
                device.set_selection(Some(source), cause);
            }
            (Self::Primary(device), Source::Primary(source)) => {
                device.set_selection(Some(source), cause);
            }
            _ => {}
        }
    }

    pub(super) fn release(&self) {
        match self {
            Self::Clipboard(device) if device.version() >= 2 => device.release(),
            Self::Clipboard(_) => {}
            Self::Primary(device) => device.destroy(),
        }
    }
}

/// What this window offers.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::wayland) enum Source {
    Clipboard(WlDataSource),
    Primary(ZwpPrimarySelectionSourceV1),
}

impl Source {
    pub(super) fn offer(&self, name: &str) {
        match self {
            Self::Clipboard(source) => source.offer(name.to_owned()),
            Self::Primary(source) => source.offer(name.to_owned()),
        }
    }

    pub(super) fn destroy(&self) {
        match self {
            Self::Clipboard(source) => source.destroy(),
            Self::Primary(source) => source.destroy(),
        }
    }
}

/// The best form of a text that a program has offered so far, with the name that the program
/// gives it.
#[derive(Debug, Default)]
pub(in crate::wayland) struct OfferedText(Mutex<Option<(TextTarget, String)>>);

impl OfferedText {
    fn add(&self, name: &str) {
        let Some(target) = TextTarget::named(name) else {
            return;
        };
        let mut best = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if best.as_ref().is_none_or(|(best, _)| target < *best) {
            *best = Some((target, name.to_owned()));
        }
    }

    fn best(&self) -> Option<(TextTarget, String)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// What another program offers.
pub(super) enum Offer {
    Clipboard(WlDataOffer),
    Primary(ZwpPrimarySelectionOfferV1),
}

impl Offer {
    /// The form of a text that keeps the most of it. `None` if it is no text.
    pub(super) fn best_target(&self) -> Option<(TextTarget, String)> {
        let offered: &OfferedText = match self {
            Self::Clipboard(offer) => offer.data()?,
            Self::Primary(offer) => offer.data()?,
        };
        offered.best()
    }

    pub(super) fn receive(&self, name: String, pipe: BorrowedFd<'_>) {
        match self {
            Self::Clipboard(offer) => offer.receive(name, pipe),
            Self::Primary(offer) => offer.receive(name, pipe),
        }
    }

    pub(super) fn destroy(&self) {
        match self {
            Self::Clipboard(offer) => offer.destroy(),
            Self::Primary(offer) => offer.destroy(),
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Selection { id } => {
                let shelf = state.clipboard.shelf(Selection::Clipboard);
                shelf.take_offer(id.map(Offer::Clipboard));
            }
            // Nothing can be dropped on the window.
            wl_data_device::Event::Enter {
                id: Some(offer), ..
            } => offer.destroy(),
            _ => {}
        }
    }

    /// A device creates nothing but offers.
    fn event_created_child(_: u16, queue: &QueueHandle<Self>) -> Arc<dyn ObjectData> {
        queue.make_data::<WlDataOffer, _>(OfferedText::default())
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpPrimarySelectionDeviceV1,
        event: zwp_primary_selection_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_primary_selection_device_v1::Event::Selection { id } = event {
            let shelf = state.clipboard.shelf(Selection::Primary);
            shelf.take_offer(id.map(Offer::Primary));
        }
    }

    /// A device creates nothing but offers.
    fn event_created_child(_: u16, queue: &QueueHandle<Self>) -> Arc<dyn ObjectData> {
        queue.make_data::<ZwpPrimarySelectionOfferV1, _>(OfferedText::default())
    }
}

impl Dispatch<WlDataOffer, OfferedText> for State {
    fn event(
        _: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        offered: &OfferedText,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            offered.add(&mime_type);
        }
    }
}

impl Dispatch<ZwpPrimarySelectionOfferV1, OfferedText> for State {
    fn event(
        _: &mut Self,
        _: &ZwpPrimarySelectionOfferV1,
        event: zwp_primary_selection_offer_v1::Event,
        offered: &OfferedText,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = event {
            offered.add(&mime_type);
        }
    }
}

impl Dispatch<WlDataSource, ()> for State {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let source = Source::Clipboard(source.clone());
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                state.clipboard.send(&source, &mime_type, fd);
            }
            wl_data_source::Event::Cancelled => state.clipboard.cancelled(&source),
            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, ()> for State {
    fn event(
        state: &mut Self,
        source: &ZwpPrimarySelectionSourceV1,
        event: zwp_primary_selection_source_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let source = Source::Primary(source.clone());
        match event {
            zwp_primary_selection_source_v1::Event::Send { mime_type, fd } => {
                state.clipboard.send(&source, &mime_type, fd);
            }
            zwp_primary_selection_source_v1::Event::Cancelled => {
                state.clipboard.cancelled(&source);
            }
            _ => {}
        }
    }
}

delegate_noop!(State: WlDataDeviceManager);
delegate_noop!(State: ZwpPrimarySelectionDeviceManagerV1);
