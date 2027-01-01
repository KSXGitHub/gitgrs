use super::part_bytes;
use crate::display::Display;
use std::time::Instant;
use x11rb::{
    errors::ConnectionError,
    protocol::xproto::{
        Atom, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, PropMode, Property,
        PropertyNotifyEvent, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent,
        Window,
    },
    wrapper::ConnectionExt as _,
};

/// A text on its way to another program.
pub(super) struct Outgoing {
    requestor: Window,
    property: Atom,
    target: Atom,
    bytes: Vec<u8>,
    /// How many bytes have been sent. `None` once the end has been.
    sent: Option<usize>,
    moved: Instant,
}

impl Outgoing {
    /// Write a short text at once, and begin to send a long one in parts.
    pub(super) fn new(
        display: &Display,
        requestor: Window,
        property: Atom,
        target: Atom,
        bytes: Vec<u8>,
    ) -> Result<Self, ConnectionError> {
        let connection = &display.connection;
        let fits = bytes.len() <= part_bytes(display);
        if fits {
            let mode = PropMode::REPLACE;
            connection.change_property8(mode, requestor, property, target, &bytes)?;
        } else {
            let events = EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY;
            let attributes = ChangeWindowAttributesAux::new().event_mask(events);
            connection.change_window_attributes(requestor, &attributes)?;
            let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
            let kind = display.atoms.INCR;
            connection.change_property32(PropMode::REPLACE, requestor, property, kind, &[size])?;
        }
        Ok(Self {
            requestor,
            property,
            target,
            bytes,
            sent: (!fits).then_some(0),
            moved: Instant::now(),
        })
    }

    pub(super) fn requestor(&self) -> Window {
        self.requestor
    }

    pub(super) fn moved(&self) -> Instant {
        self.moved
    }

    pub(super) fn is_done(&self) -> bool {
        self.sent.is_none()
    }

    /// Send the next part once the program has deleted the one before. An empty part
    /// ends the text.
    pub(super) fn property_changed(
        &mut self,
        display: &Display,
        change: &PropertyNotifyEvent,
    ) -> Result<(), ConnectionError> {
        let is_taken = change.window == self.requestor
            && change.atom == self.property
            && change.state == Property::DELETE;
        let Some(sent) = self.sent.filter(|_| is_taken) else {
            return Ok(());
        };
        let rest = self.bytes.get(sent..).unwrap_or_default();
        let length = rest.len().min(part_bytes(display));
        let part = rest.get(..length).unwrap_or_default();
        display.connection.change_property8(
            PropMode::REPLACE,
            self.requestor,
            self.property,
            self.target,
            part,
        )?;
        self.sent = (length > 0).then(|| sent.saturating_add(length));
        self.moved = Instant::now();
        Ok(())
    }
}

/// Tell a program that its request was answered, or with `NONE` that it was not.
pub(super) fn notify(
    display: &Display,
    request: &SelectionRequestEvent,
    property: Atom,
) -> Result<(), ConnectionError> {
    let answer = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: request.requestor,
        selection: request.selection,
        target: request.target,
        property,
    };
    display
        .connection
        .send_event(false, request.requestor, EventMask::NO_EVENT, answer)?;
    Ok(())
}
