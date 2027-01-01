use super::{
    files::{Item, ItemKind, Section},
    listing::Listing,
};
use crate::widget::context_menu;
use egui::{Button, Response};

/// What the user wants to be done with the chosen files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Request {
    /// Stage what is not staged, and the opposite.
    Activate,
    Stage,
    Unstage,
    Discard,
    Delete,
    Edit,
    CopyPaths,
    CreatePatch,
}

/// Whether a change of the file can be taken back to what the index holds.
pub(super) fn can_discard(item: &Item) -> bool {
    matches!(item.kind, ItemKind::File(_)) && !item.is_submodule()
}

/// Whether the file can be deleted. A repository that is inside of this one may hold work that
/// is nowhere else.
pub(super) fn can_delete(item: &Item) -> bool {
    matches!(item.kind, ItemKind::File(_))
}

/// Whether the change of the file can be written down. What a conflict would become, and what
/// is in another repository, is not known yet.
pub(super) fn has_patch(item: &Item) -> bool {
    matches!(item.kind, ItemKind::File(_))
}

impl Request {
    fn label(self, is_single: bool) -> &'static str {
        match self {
            Self::Activate => "",
            Self::Stage => "Stage changes",
            Self::Unstage => "Unstage changes",
            Self::Discard => "Discard changes…",
            Self::Delete if is_single => "Delete file…",
            Self::Delete => "Delete files…",
            Self::Edit if is_single => "Edit file",
            Self::Edit => "Edit files",
            Self::CopyPaths if is_single => "Copy path",
            Self::CopyPaths => "Copy paths",
            Self::CreatePatch => "Create patch…",
        }
    }

    fn shortcut(self) -> &'static str {
        match self {
            Self::Stage => "Ctrl+S",
            Self::Unstage => "Ctrl+U",
            Self::Discard => "Ctrl+D",
            Self::Edit => "Ctrl+E",
            Self::Activate | Self::Delete | Self::CopyPaths | Self::CreatePatch => "",
        }
    }

    /// Whether the request makes sense for the chosen files.
    pub(super) fn is_possible(self, section: Section, chosen: &[&Item]) -> bool {
        if chosen.is_empty() {
            return false;
        }
        let any = |is_right: fn(&Item) -> bool| chosen.iter().any(|item| is_right(item));
        match self {
            Self::Activate => section != Section::Submodule,
            Self::Stage => matches!(section, Section::Unstaged | Section::Untracked),
            Self::Unstage => section == Section::Staged,
            Self::Discard => section == Section::Unstaged && any(can_discard),
            Self::Delete => section == Section::Untracked && any(can_delete),
            Self::Edit => chosen.iter().all(|item| item.is_file()),
            Self::CopyPaths => true,
            Self::CreatePatch => any(has_patch),
        }
    }
}

fn offered(section: Section) -> &'static [Request] {
    match section {
        Section::Staged => &[
            Request::Unstage,
            Request::Edit,
            Request::CopyPaths,
            Request::CreatePatch,
        ],
        Section::Unstaged => &[
            Request::Stage,
            Request::Discard,
            Request::Edit,
            Request::CopyPaths,
            Request::CreatePatch,
        ],
        Section::Untracked => &[
            Request::Stage,
            Request::Delete,
            Request::Edit,
            Request::CopyPaths,
            Request::CreatePatch,
        ],
        Section::Submodule => &[Request::CopyPaths],
    }
}

/// Draw the menu of the chosen files. Returns what was chosen from it.
pub(super) fn show_menu(response: &Response, listing: &Listing) -> Option<Request> {
    let mut request = None;
    context_menu(response, |ui| {
        let chosen = listing.chosen();
        let section = listing.choice.section;
        for &offered in offered(section) {
            let label = offered.label(chosen.len() == 1);
            let button = Button::new(label).shortcut_text(offered.shortcut());
            let is_possible = offered.is_possible(section, &chosen);
            if ui.add_enabled(is_possible, button).clicked() {
                request = Some(offered);
            }
        }
    });
    request
}

#[cfg(test)]
mod tests;
