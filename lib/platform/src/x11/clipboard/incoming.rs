use super::target::TextTarget;
use crate::{
    clipboard::Paste,
    x11::display::{Display, unless_lost},
};
use std::time::Instant;
use x11rb::{
    NONE,
    errors::ConnectionError,
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ConnectionExt, GetPropertyReply, Property, SelectionNotifyEvent, Window,
        },
    },
};

/// The longest text that is pasted. Nobody means to paste a longer one into a field.
const MOST_BYTES: usize = 64 * 1024 * 1024;

enum Stage {
    /// The owner was asked what it offers.
    Targets,
    Text(TextTarget),
    /// The owner sends the text in parts.
    Parts(TextTarget, Vec<u8>),
    Done,
}

/// A text on its way from another program.
///
/// Each has a window of its own, so that a late answer cannot be taken for that of
/// another transfer.
pub(super) struct Incoming {
    window: Window,
    selection: Atom,
    paste: Paste,
    stage: Stage,
    /// The targets to ask for if the current one cannot be had, the best one last.
    remaining: Vec<TextTarget>,
    moved: Instant,
}

impl Incoming {
    pub(super) fn new(
        display: &Display,
        window: Window,
        selection: Atom,
        paste: Paste,
    ) -> Result<Self, ConnectionError> {
        let incoming = Self {
            window,
            selection,
            paste,
            stage: Stage::Targets,
            remaining: Vec::new(),
            moved: Instant::now(),
        };
        incoming.ask(display, display.atoms.TARGETS)?;
        Ok(incoming)
    }

    pub(super) fn paste(&self) -> Paste {
        self.paste
    }

    pub(super) fn moved(&self) -> Instant {
        self.moved
    }

    pub(super) fn is_done(&self) -> bool {
        matches!(self.stage, Stage::Done)
    }

    fn ask(&self, display: &Display, target: Atom) -> Result<(), ConnectionError> {
        display.connection.convert_selection(
            self.window,
            self.selection,
            target,
            display.atoms._GITGRS_TRANSFER,
            display.last_input(),
        )?;
        Ok(())
    }

    /// Returns the text when it is complete.
    pub(super) fn handle(
        &mut self,
        display: &Display,
        event: &Event,
    ) -> Result<Option<String>, ConnectionError> {
        let text = match event {
            Event::SelectionNotify(answer) if answer.requestor == self.window => {
                self.moved = Instant::now();
                self.answered(display, answer)?
            }
            Event::PropertyNotify(change)
                if change.window == self.window && change.state == Property::NEW_VALUE =>
            {
                self.moved = Instant::now();
                self.part_arrived(display)?
            }
            _ => None,
        };
        if self.is_done() {
            self.abandon(display)?;
        }
        Ok(text)
    }

    /// Stop listening for answers.
    pub(super) fn abandon(&self, display: &Display) -> Result<(), ConnectionError> {
        display.connection.destroy_window(self.window)?;
        Ok(())
    }

    fn answered(
        &mut self,
        display: &Display,
        answer: &SelectionNotifyEvent,
    ) -> Result<Option<String>, ConnectionError> {
        let property = match answer.property {
            NONE => None,
            _ => self.take_property(display)?,
        };
        match (&self.stage, property) {
            (Stage::Targets, offered) => {
                self.remaining = text_targets(display, offered.as_ref());
                self.ask_next(display)?;
            }
            (Stage::Text(_), None) => self.ask_next(display)?,
            (Stage::Text(target), Some(property)) if property.type_ == display.atoms.INCR => {
                self.stage = Stage::Parts(*target, Vec::new());
            }
            (Stage::Text(target), Some(property)) => {
                let text = target.decode(&property.value);
                self.stage = Stage::Done;
                return Ok(Some(text));
            }
            (Stage::Parts(..) | Stage::Done, _) => {}
        }
        Ok(None)
    }

    fn ask_next(&mut self, display: &Display) -> Result<(), ConnectionError> {
        self.stage = match self.remaining.pop() {
            Some(target) => {
                self.ask(display, target.atom(&display.atoms))?;
                Stage::Text(target)
            }
            None => Stage::Done,
        };
        Ok(())
    }

    /// An empty part ends the text.
    fn part_arrived(&mut self, display: &Display) -> Result<Option<String>, ConnectionError> {
        if !matches!(self.stage, Stage::Parts(..)) {
            return Ok(None);
        }
        let part = self.take_property(display)?;
        let (Stage::Parts(target, so_far), Some(part)) = (&mut self.stage, part) else {
            return Ok(None);
        };
        if !part.value.is_empty() {
            so_far.extend(&part.value);
            return Ok(None);
        }
        let text = target.decode(so_far);
        self.stage = Stage::Done;
        Ok(Some(text))
    }

    /// Read what the owner wrote, and delete it, which tells the owner to go on. If it is
    /// too long, the transfer is over.
    fn take_property(
        &mut self,
        display: &Display,
    ) -> Result<Option<GetPropertyReply>, ConnectionError> {
        let so_far = match &self.stage {
            Stage::Parts(_, so_far) => so_far.len(),
            _ => 0,
        };
        // X counts the length to read in units of four bytes.
        let room = MOST_BYTES.saturating_sub(so_far).div_ceil(4);
        let room = u32::try_from(room).unwrap_or(u32::MAX);
        let property = display.atoms._GITGRS_TRANSFER;
        let reply = display
            .connection
            .get_property(true, self.window, property, AtomEnum::ANY, 0, room)?
            .reply();
        let Some(reply) = unless_lost(reply)?.filter(|reply| reply.type_ != NONE) else {
            return Ok(None);
        };
        if reply.bytes_after > 0 {
            self.stage = Stage::Done;
            return Ok(None);
        }
        Ok(Some(reply))
    }
}

/// The targets to ask for, the best one last. `None` is an owner that does not say
/// what it offers.
fn text_targets(display: &Display, offered: Option<&GetPropertyReply>) -> Vec<TextTarget> {
    let Some(offered) = offered else {
        return TextTarget::WIDELY_KNOWN.into_iter().rev().collect();
    };
    let offered: Vec<_> = offered.value32().into_iter().flatten().collect();
    TextTarget::BEST_FIRST
        .into_iter()
        .rev()
        .filter(|target| offered.contains(&target.atom(&display.atoms)))
        .collect()
}
