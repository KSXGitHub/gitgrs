//! The texts that programs copy and select, and how they get from one to the other.
//!
//! A text travels through a pipe between the two programs. Either of them may be slow or
//! stop, so nothing here waits: every transfer goes on when its pipe is ready.

pub(super) use offer::Managers;

use super::{State, serial::Serial};
use crate::{
    clipboard::{MOST_TRANSFERS, Paste, Pasted, Selection, TextTarget},
    window_system::InputEvent,
};
use offer::{Device, Offer, Source};
use rustix::event::PollFlags;
use std::{
    io::pipe,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::Arc,
    time::{Duration, Instant},
};
use transfer::{Incoming, Outgoing};
use wayland_client::QueueHandle;

mod offer;
mod transfer;

/// A text that other programs may ask for.
struct Copied {
    text: Arc<str>,
    /// `None` where the compositor passes no text on, and only this window can paste it.
    source: Option<Source>,
}

/// One of the two selections.
#[derive(Default)]
struct Shelf {
    device: Option<Device>,
    /// What this window offers.
    copied: Option<Copied>,
    /// What another program offers.
    offer: Option<Offer>,
}

pub(super) struct Clipboard {
    clipboard: Shelf,
    primary: Shelf,
    /// A transfer whose other side has not moved for so long is given up.
    patience: Duration,
    incoming: Vec<Incoming>,
    outgoing: Vec<Outgoing>,
}

impl Clipboard {
    pub(super) fn new(patience: Duration) -> Self {
        Self {
            clipboard: Shelf::default(),
            primary: Shelf::default(),
            patience,
            incoming: Vec::new(),
            outgoing: Vec::new(),
        }
    }

    fn shelf(&mut self, selection: Selection) -> &mut Shelf {
        match selection {
            Selection::Clipboard => &mut self.clipboard,
            Selection::Primary => &mut self.primary,
        }
    }

    /// Follow the devices of another user, or of none.
    pub(super) fn set_devices(&mut self, clipboard: Option<Device>, primary: Option<Device>) {
        for (selection, device) in [
            (Selection::Clipboard, clipboard),
            (Selection::Primary, primary),
        ] {
            let shelf = self.shelf(selection);
            shelf.device.iter().for_each(Device::release);
            shelf.device = device;
            shelf.take_offer(None);
        }
    }

    /// Offer a text to every program, this one included.
    pub(super) fn offer(
        &mut self,
        selection: Selection,
        text: String,
        cause: Option<Serial>,
        managers: &Managers,
        queue: &QueueHandle<State>,
    ) {
        let shelf = self.shelf(selection);
        let device = shelf.device.as_ref().zip(cause);
        let source = device.and_then(|(device, cause)| {
            let source = managers.source(selection, queue)?;
            for target in TextTarget::BEST_FIRST {
                source.offer(target.name());
            }
            device.select(&source, cause);
            Some(source)
        });
        let text = text.into();
        if let Some(before) = shelf.copied.replace(Copied { text, source }) {
            before.forget();
        }
    }

    /// Ask for a text. It is returned if this window offers it, and otherwise arrives later,
    /// if at all.
    pub(super) fn ask(&mut self, paste: Paste) -> Option<Pasted> {
        let is_full = self.incoming.len() >= MOST_TRANSFERS;
        let shelf = self.shelf(paste.selection());
        if let Some(copied) = &shelf.copied {
            let text = copied.text.to_string();
            return Some(Pasted { paste, text });
        }
        let offer = shelf.offer.as_ref().filter(|_| !is_full)?;
        let (target, name) = offer.best_target()?;
        // Without a pipe, there is no text, as if the other program did not answer.
        let (reader, writer) = pipe().ok()?;
        let incoming = Incoming::new(reader, target, paste).ok()?;
        offer.receive(name, writer.as_fd());
        self.incoming.push(incoming);
        None
    }

    /// Send the text of a source to the program that asks for it.
    fn send(&mut self, source: &Source, name: &str, pipe: OwnedFd) {
        let copied = [&self.clipboard.copied, &self.primary.copied]
            .into_iter()
            .flatten()
            .find(|copied| copied.source.as_ref() == Some(source));
        let target = TextTarget::named(name);
        let Some((copied, target)) = copied.zip(target) else {
            return;
        };
        let bytes = target.encode(&copied.text);
        if self.outgoing.len() < MOST_TRANSFERS
            && let Ok(mut outgoing) = Outgoing::new(pipe, bytes)
        {
            outgoing.advance();
            self.outgoing.push(outgoing);
        }
        self.outgoing.retain(|outgoing| !outgoing.is_done());
    }

    /// Another program offers something now.
    fn cancelled(&mut self, source: &Source) {
        for shelf in [&mut self.clipboard, &mut self.primary] {
            let lost = shelf
                .copied
                .take_if(|copied| copied.source.as_ref() == Some(source));
            lost.into_iter().for_each(Copied::forget);
        }
    }

    /// Move every transfer as far as it goes. Returns the texts that are complete.
    pub(super) fn advance(&mut self) -> Vec<Pasted> {
        self.outgoing.iter_mut().for_each(Outgoing::advance);
        self.outgoing.retain(|outgoing| !outgoing.is_done());
        let incoming = self.incoming.iter_mut();
        let pasted = incoming.filter_map(Incoming::advance).collect();
        self.incoming.retain(|incoming| !incoming.is_done());
        pasted
    }

    /// When to give up the next transfer if its other side does not move before. `None`
    /// without transfers.
    pub(super) fn deadline(&self) -> Option<Instant> {
        let outgoing = self.outgoing.iter().map(Outgoing::moved);
        let incoming = self.incoming.iter().map(Incoming::moved);
        outgoing.chain(incoming).min()?.checked_add(self.patience)
    }

    /// Give up every transfer whose deadline has passed. A text that came later would be
    /// pasted into whatever has the focus by then.
    pub(super) fn give_up_stalled(&mut self, now: Instant) {
        let patience = self.patience;
        let is_stalled = |moved: Instant| now.saturating_duration_since(moved) >= patience;
        self.outgoing.retain(|one| !is_stalled(one.moved()));
        self.incoming.retain(|one| !is_stalled(one.moved()));
    }

    /// Whether another program is still taking a text.
    pub(super) fn is_sending(&self) -> bool {
        !self.outgoing.is_empty()
    }

    /// The pipes to wait for, and what for.
    pub(super) fn sources(&self) -> impl Iterator<Item = (BorrowedFd<'_>, PollFlags)> {
        let outgoing = self.outgoing.iter().map(Outgoing::source);
        outgoing.chain(self.incoming.iter().map(Incoming::source))
    }
}

impl Copied {
    fn forget(self) {
        self.source.iter().for_each(Source::destroy);
    }
}

impl Shelf {
    /// Follow what the compositor says that there is to paste. A text that it never took from
    /// this window is not that any more.
    fn selected(&mut self, offer: Option<Offer>) {
        if offer.is_some() {
            self.copied.take_if(|copied| copied.source.is_none());
        }
        self.take_offer(offer);
    }

    fn take_offer(&mut self, offer: Option<Offer>) {
        if let Some(before) = std::mem::replace(&mut self.offer, offer) {
            before.destroy();
        }
    }
}

impl State {
    /// Move the transfers, and queue the texts that are complete.
    pub(super) fn advance_transfers(&mut self) {
        for pasted in self.clipboard.advance() {
            self.push_input(InputEvent::Pasted(pasted));
        }
    }
}
