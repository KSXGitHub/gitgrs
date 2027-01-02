//! What the clipboards of every window system have in common.

pub(crate) use own_text::OwnText;
pub(crate) use target::TextTarget;

use egui::Pos2;

mod own_text;
mod target;

/// How many texts are on their way at once in each direction. Without a limit, a program
/// that asks again and again and takes no answer uses up the memory.
pub(crate) const MOST_TRANSFERS: usize = 32;

/// The longest text that is pasted. Nobody means to paste a longer one into a field.
pub(crate) const MOST_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Selection {
    /// What the user copied.
    Clipboard,
    /// What the user selected last.
    Primary,
}

/// Where a text that the user wants to paste comes from and goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Paste {
    /// The clipboard, into what has the focus.
    Clipboard,
    /// The text that is selected anywhere, to where the middle button went down.
    PrimarySelection(Pos2),
}

impl Paste {
    pub(crate) fn selection(self) -> Selection {
        match self {
            Self::Clipboard => Selection::Clipboard,
            Self::PrimarySelection(_) => Selection::Primary,
        }
    }
}

/// A text that has arrived.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pasted {
    pub(crate) paste: Paste,
    pub(crate) text: String,
}
