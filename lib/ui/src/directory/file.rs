use super::listing::Listing;
use crate::{dialog::text_field, env::Env};
use egui::{Id, Ui};
use std::{ffi::OsStr, path::Path};

/// A file that is to be written.
pub(super) struct NewFile {
    pub(super) name: String,
    /// What is in the directory that it goes to.
    listing: Listing,
}

/// What is in the way of a new file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Obstacle {
    None,
    /// The directory has not been read yet.
    Unknown,
    /// What the user has entered is no name of a file.
    NoName,
    File,
    Directory,
}

impl NewFile {
    pub(super) fn new(name: String) -> Self {
        Self {
            name,
            listing: Listing::default(),
        }
    }

    pub(super) fn field() -> Id {
        Id::unique("file name")
    }

    /// Draw the field for the name. Returns whether Enter was pressed in it.
    pub(super) fn show(&mut self, ui: &mut Ui, directory: &Path, env: &Env<'_>) -> bool {
        self.listing.update(directory, env);
        text_field(ui, "File name", &mut self.name, Self::field())
    }

    pub(super) fn obstacle(&self) -> Obstacle {
        let name = OsStr::new(&self.name);
        if self.name.contains(['/', '\0']) || ["", ".", ".."].contains(&self.name.as_str()) {
            Obstacle::NoName
        } else if self.listing.is_reading() {
            Obstacle::Unknown
        } else if self.listing.has_directory(name) {
            Obstacle::Directory
        } else if self.listing.has_file(name) {
            Obstacle::File
        } else {
            Obstacle::None
        }
    }
}
