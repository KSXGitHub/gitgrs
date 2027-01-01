//! The texts that programs copy and select, and how they get from one to the other.
//!
//! The owner of a text answers in its own time, or never. So nothing here waits: every
//! transfer goes on when an event of its own arrives.
//! <https://x.org/releases/current/doc/xorg-docs/icccm/icccm.html#Peer_to_Peer_Communication_by_Means_of_Selections>

use crate::{
    display::{Display, unless_lost},
    error::PlatformError,
    input::Paste,
};
use incoming::Incoming;
use outgoing::Outgoing;
use std::{
    cell::OnceCell,
    sync::Arc,
    time::{Duration, Instant},
};
use target::TextTarget;
use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    errors::{ConnectionError, ReplyOrIdError},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
            SelectionRequestEvent, Timestamp, Window, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

mod incoming;
mod outgoing;
mod target;

#[cfg(test)]
mod tests;

/// How many texts are on their way at once in each direction. Without a limit, a program
/// that asks again and again and takes no answer uses up the memory.
const MOST_TRANSFERS: usize = 32;

/// The most bytes of a text that go into one property.
const PART_BYTES: usize = 256 * 1024;

/// What a request needs besides the text that it carries.
const REQUEST_HEADER_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Selection {
    /// What the user copied.
    Clipboard,
    /// What the user selected last.
    Primary,
}

/// A text that another program may ask for.
struct Offer {
    selection: Selection,
    text: Arc<str>,
    latin1: OnceCell<Arc<[u8]>>,
    since: Timestamp,
}

impl Offer {
    /// The text in the form of a target. All who ask for it share the bytes.
    fn bytes(&self, target: TextTarget) -> Arc<[u8]> {
        let encode = || target.encode(&self.text);
        match target {
            TextTarget::Latin1 => Arc::clone(self.latin1.get_or_init(encode)),
            _ => encode(),
        }
    }
}

/// A text that has arrived.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pasted {
    pub(crate) paste: Paste,
    pub(crate) text: String,
}

pub(crate) struct Clipboard<'display> {
    display: &'display Display,
    /// Stands for the app towards other programs. It is never shown.
    window: Window,
    /// A transfer whose other side has not moved for so long is given up.
    patience: Duration,
    offers: Vec<Offer>,
    incoming: Vec<Incoming>,
    outgoing: Vec<Outgoing>,
    /// Whether the clipboard manager has been asked to keep the text and has not
    /// answered.
    is_handing_over: bool,
}

impl<'display> Clipboard<'display> {
    pub(crate) fn new(
        display: &'display Display,
        patience: Duration,
    ) -> Result<Self, PlatformError> {
        Ok(Self {
            display,
            window: hidden_window(display)?,
            patience,
            offers: Vec::new(),
            incoming: Vec::new(),
            outgoing: Vec::new(),
            is_handing_over: false,
        })
    }

    /// Offer a text to every program, this one included.
    pub(crate) fn offer(
        &mut self,
        selection: Selection,
        text: String,
    ) -> Result<(), ConnectionError> {
        let since = self.display.last_input();
        self.offers.retain(|offer| offer.selection != selection);
        if self.owns(selection, since)? || self.owns(selection, CURRENT_TIME)? {
            self.offers.push(Offer {
                selection,
                text: text.into(),
                latin1: OnceCell::new(),
                since,
            });
        }
        Ok(())
    }

    /// Become the owner of a selection. The server refuses if another program became
    /// it later than `since`.
    fn owns(&self, selection: Selection, since: Timestamp) -> Result<bool, ConnectionError> {
        let connection = &self.display.connection;
        let atom = self.atom(selection);
        connection.set_selection_owner(self.window, atom, since)?;
        let owner = unless_lost(connection.get_selection_owner(atom)?.reply())?;
        Ok(owner.is_some_and(|reply| reply.owner == self.window))
    }

    fn atom(&self, selection: Selection) -> Atom {
        match selection {
            Selection::Clipboard => self.display.atoms.CLIPBOARD,
            Selection::Primary => AtomEnum::PRIMARY.into(),
        }
    }

    /// Ask for a text. It is returned if this window offers it, and otherwise arrives
    /// later, if at all.
    pub(crate) fn ask(&mut self, paste: Paste) -> Result<Option<Pasted>, PlatformError> {
        let selection = match paste {
            Paste::Clipboard => Selection::Clipboard,
            Paste::PrimarySelection(_) => Selection::Primary,
        };
        let own = self
            .offers
            .iter()
            .find(|offer| offer.selection == selection);
        if let Some(offer) = own {
            let text = offer.text.to_string();
            return Ok(Some(Pasted { paste, text }));
        }
        if self.incoming.len() >= MOST_TRANSFERS {
            return Ok(None);
        }
        let window = hidden_window(self.display)?;
        let incoming = Incoming::new(self.display, window, self.atom(selection), paste)?;
        self.incoming.push(incoming);
        Ok(None)
    }

    /// When to give up the next transfer if its other side does not move before. `None`
    /// without transfers.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        let outgoing = self.outgoing.iter().map(Outgoing::moved);
        let incoming = self.incoming.iter().map(Incoming::moved);
        outgoing.chain(incoming).min()?.checked_add(self.patience)
    }

    /// Give up every transfer whose deadline has passed. A text that came later would be
    /// pasted into whatever has the focus by then.
    pub(crate) fn give_up_stalled(&mut self, now: Instant) -> Result<(), ConnectionError> {
        let patience = self.patience;
        let is_stalled = |moved: Instant| now.saturating_duration_since(moved) >= patience;
        self.outgoing
            .retain(|outgoing| !is_stalled(outgoing.moved()));
        let stalled = self
            .incoming
            .extract_if(.., |incoming| is_stalled(incoming.moved()));
        for incoming in stalled {
            incoming.abandon(self.display)?;
        }
        Ok(())
    }

    /// Move the transfers that an event is about. Returns a text that is complete.
    pub(crate) fn handle(&mut self, event: &Event) -> Result<Option<Pasted>, PlatformError> {
        match event {
            Event::SelectionRequest(request) => self.answer(request)?,
            Event::SelectionClear(event) => {
                let lost: Vec<_> = [Selection::Clipboard, Selection::Primary]
                    .into_iter()
                    .filter(|selection| self.atom(*selection) == event.selection)
                    .collect();
                self.offers.retain(|offer| !lost.contains(&offer.selection));
            }
            Event::SelectionNotify(event) if event.requestor == self.window => {
                self.is_handing_over = false;
            }
            Event::SelectionNotify(_) => return self.receive(event),
            Event::PropertyNotify(change) => {
                for outgoing in &mut self.outgoing {
                    outgoing.property_changed(self.display, change)?;
                }
                self.outgoing.retain(|outgoing| !outgoing.is_done());
                return self.receive(event);
            }
            Event::DestroyNotify(event) => {
                self.outgoing
                    .retain(|outgoing| outgoing.requestor() != event.window);
            }
            _ => {}
        }
        Ok(None)
    }

    fn receive(&mut self, event: &Event) -> Result<Option<Pasted>, PlatformError> {
        let mut pasted = None;
        for incoming in &mut self.incoming {
            if let Some(text) = incoming.handle(self.display, event)? {
                let paste = incoming.paste();
                pasted = Some(Pasted { paste, text });
            }
        }
        self.incoming.retain(|incoming| !incoming.is_done());
        Ok(pasted)
    }

    fn answer(&mut self, request: &SelectionRequestEvent) -> Result<(), ConnectionError> {
        // Programs from before ICCCM leave the property out.
        let property = match request.property {
            NONE => request.target,
            property => property,
        };
        let is_answered = match request.target == self.display.atoms.MULTIPLE {
            true => self.answer_multiple(request, property)?,
            false => self.convert(request, request.target, property)?,
        };
        let answer = match is_answered {
            true => property,
            false => NONE,
        };
        outgoing::notify(self.display, request, answer)
    }

    /// Answer a list of pairs of a target and a property. The target of each pair that
    /// cannot be had is replaced by nothing.
    fn answer_multiple(
        &mut self,
        request: &SelectionRequestEvent,
        property: Atom,
    ) -> Result<bool, ConnectionError> {
        let connection = &self.display.connection;
        let kind = self.display.atoms.ATOM_PAIR;
        let reply = connection
            .get_property(
                false,
                request.requestor,
                property,
                AtomEnum::ANY,
                0,
                u32::MAX,
            )?
            .reply();
        let Some(reply) = unless_lost(reply)? else {
            return Ok(false);
        };
        let atoms: Vec<_> = reply.value32().into_iter().flatten().collect();
        let (pairs, _) = atoms.as_chunks();
        let mut answers = Vec::with_capacity(atoms.len());
        for [target, destination] in pairs {
            let answer = match self.convert(request, *target, *destination)? {
                true => *target,
                false => NONE,
            };
            answers.extend([answer, *destination]);
        }
        connection.change_property32(
            PropMode::REPLACE,
            request.requestor,
            property,
            kind,
            &answers,
        )?;
        Ok(true)
    }

    /// Write what is asked for to a property of the program that asks.
    fn convert(
        &mut self,
        request: &SelectionRequestEvent,
        target: Atom,
        property: Atom,
    ) -> Result<bool, ConnectionError> {
        let atoms = &self.display.atoms;
        let connection = &self.display.connection;
        // A program that reuses a property has given up on what it asked for before.
        self.outgoing
            .retain(|outgoing| !outgoing.goes_to(request.requestor, property));
        let Some(offer) = self
            .offers
            .iter()
            .find(|offer| self.atom(offer.selection) == request.selection)
        else {
            return Ok(false);
        };
        let set_numbers = |kind: AtomEnum, numbers: &[u32]| {
            connection
                .change_property32(
                    PropMode::REPLACE,
                    request.requestor,
                    property,
                    kind,
                    numbers,
                )
                .map(|_| true)
        };
        if target == atoms.TARGETS {
            let special = [
                atoms.TARGETS,
                atoms.TIMESTAMP,
                atoms.MULTIPLE,
                atoms.SAVE_TARGETS,
            ];
            let texts = TextTarget::BEST_FIRST.map(|target| target.atom(atoms));
            return set_numbers(AtomEnum::ATOM, &[&special[..], &texts].concat());
        }
        if target == atoms.TIMESTAMP {
            return set_numbers(AtomEnum::INTEGER, &[offer.since]);
        }
        if target == atoms.SAVE_TARGETS {
            return set_numbers(AtomEnum::NONE, &[]);
        }
        let text = TextTarget::BEST_FIRST
            .into_iter()
            .find(|text| text.atom(atoms) == target)
            .map(|text| offer.bytes(text));
        match text {
            Some(bytes) => self.send(request.requestor, property, target, bytes),
            None => Ok(false),
        }
    }

    /// Write a short text at once, and begin to send a long one in parts. Returns whether
    /// the program gets it.
    fn send(
        &mut self,
        requestor: Window,
        property: Atom,
        target: Atom,
        bytes: Arc<[u8]>,
    ) -> Result<bool, ConnectionError> {
        if bytes.len() <= part_bytes(self.display) {
            let connection = &self.display.connection;
            connection.change_property8(PropMode::REPLACE, requestor, property, target, &bytes)?;
            return Ok(true);
        }
        if self.outgoing.len() >= MOST_TRANSFERS {
            return Ok(false);
        }
        let transfer = Outgoing::new(self.display, requestor, property, target, bytes)?;
        self.outgoing.push(transfer);
        Ok(true)
    }

    /// Ask the clipboard manager to keep the copied text, which is gone otherwise once
    /// the window closes.
    pub(crate) fn begin_handover(&mut self) -> Result<(), ConnectionError> {
        let atoms = &self.display.atoms;
        let connection = &self.display.connection;
        let has_text = self
            .offers
            .iter()
            .any(|offer| offer.selection == Selection::Clipboard);
        let manager = unless_lost(
            connection
                .get_selection_owner(atoms.CLIPBOARD_MANAGER)?
                .reply(),
        )?;
        if !has_text || manager.is_none_or(|reply| reply.owner == NONE) {
            return Ok(());
        }
        let texts = TextTarget::BEST_FIRST.map(|target| target.atom(atoms));
        connection.change_property32(
            PropMode::REPLACE,
            self.window,
            atoms._GITGRS_TRANSFER,
            AtomEnum::ATOM,
            &texts,
        )?;
        connection.convert_selection(
            self.window,
            atoms.CLIPBOARD_MANAGER,
            atoms.SAVE_TARGETS,
            atoms._GITGRS_TRANSFER,
            self.display.last_input(),
        )?;
        self.is_handing_over = true;
        Ok(())
    }

    /// Whether the clipboard manager is still taking the text.
    pub(crate) fn is_handing_over(&self) -> bool {
        self.is_handing_over || !self.outgoing.is_empty()
    }
}

/// Create a window that receives the events of its own properties and is never shown.
fn hidden_window(display: &Display) -> Result<Window, ReplyOrIdError> {
    let window = display.connection.generate_id()?;
    let events = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    display.connection.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        display.root,
        -1,
        -1,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        COPY_FROM_PARENT,
        &events,
    )?;
    Ok(window)
}

/// How much of a text a server takes in one request.
fn part_bytes(display: &Display) -> usize {
    display
        .connection
        .maximum_request_bytes()
        .saturating_sub(REQUEST_HEADER_BYTES)
        .clamp(1, PART_BYTES)
}
