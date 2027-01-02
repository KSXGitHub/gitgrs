//! What the clipboards of every window system have in common.

use egui::Pos2;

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
