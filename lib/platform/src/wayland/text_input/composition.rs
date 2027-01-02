use egui::ImeEvent;
use std::{mem::take, ops::Range};

#[cfg(test)]
mod tests;

/// How many bytes are remembered of what the input method wrote. It takes back no more than
/// a word.
const MOST_REMEMBERED: usize = 1024;

/// The changes that an input method names one by one, and that count together.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Changes {
    /// How many bytes before the cursor are to go.
    deleted: u32,
    written: String,
    composed: String,
    /// The part of the composed text that is marked, in characters.
    marked: Option<Range<usize>>,
}

/// What an input method does to a text field.
#[derive(Debug, Default)]
pub(super) struct Composition {
    pending: Changes,
    /// Whether the text field shows a text that is being composed.
    is_composing: bool,
    /// What the input method wrote last, as long as nothing came between it and the cursor.
    last_written: String,
}

impl Composition {
    /// Take the text that is being composed, and the marked part of it in bytes.
    pub(super) fn compose(&mut self, text: String, begin: i32, end: i32) {
        let character = |byte: i32| {
            let byte = usize::try_from(byte).ok()?;
            let before = text.char_indices().take_while(|(index, _)| *index < byte);
            Some(before.count())
        };
        // A negative number hides the cursor.
        let ends = character(begin).zip(character(end));
        self.pending.marked = ends.map(|(begin, end)| begin.min(end)..begin.max(end));
        self.pending.composed = text;
    }

    pub(super) fn write(&mut self, text: String) {
        self.pending.written = text;
    }

    pub(super) fn delete(&mut self, bytes: u32) {
        self.pending.deleted = bytes;
    }

    /// Carry the changes out, in the order that the protocol demands.
    pub(super) fn finish(&mut self) -> Vec<ImeEvent> {
        let Changes {
            deleted,
            written,
            composed,
            marked,
        } = take(&mut self.pending);
        let mut events = Vec::new();
        let before_chars = self.take_back(deleted);
        if before_chars > 0 {
            events.extend(self.forget());
            events.push(ImeEvent::DeleteSurrounding {
                before_chars,
                after_chars: 0,
            });
        }
        if !written.is_empty() {
            if self.last_written.len() > MOST_REMEMBERED {
                self.last_written.clear();
            }
            self.last_written.push_str(&written);
            self.is_composing = false;
            events.push(ImeEvent::Commit(written));
        }
        if composed.is_empty() {
            events.extend(self.forget());
        } else {
            self.is_composing = true;
            events.push(ImeEvent::Preedit {
                text: composed,
                active_range_chars: marked,
            });
        }
        events
    }

    /// Take the text that is being composed out of the text field.
    pub(super) fn forget(&mut self) -> Option<ImeEvent> {
        take(&mut self.is_composing).then(|| ImeEvent::Preedit {
            text: String::new(),
            active_range_chars: None,
        })
    }

    /// Something else than the input method wrote, or the cursor is elsewhere.
    pub(super) fn forget_written(&mut self) {
        self.last_written.clear();
    }

    /// Count the characters that end the last text in so many bytes, and forget them.
    ///
    /// The input method counts bytes, and egui does not say which text is around the cursor.
    /// What the input method wrote itself is known, and nothing else is deleted.
    fn take_back(&mut self, bytes: u32) -> usize {
        let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        let length = self.last_written.len();
        let Some(rest) = length.checked_sub(bytes) else {
            return 0;
        };
        let Some((rest, deleted)) = self.last_written.split_at_checked(rest) else {
            return 0;
        };
        let count = deleted.chars().count();
        self.last_written = rest.to_owned();
        count
    }
}
