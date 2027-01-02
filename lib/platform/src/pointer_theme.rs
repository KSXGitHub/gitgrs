//! The shapes of the pointer as the themes have them.

use crate::{appearance::PortalSettings, panics::caught};
use egui::CursorIcon;
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};
use xcursor::{
    CursorTheme,
    parser::{Image, parse_xcursor},
};

#[cfg(test)]
mod tests;

/// The theme that stands for the one of the system.
const SYSTEM_THEME: &str = "default";

/// The most bytes that are read of the file of a shape.
const MOST_BYTES: u64 = 16 << 20;

/// The height of the pointer where nobody says anything.
const USUAL_HEIGHT: u32 = 24;

const SMALLEST_HEIGHT: u32 = 8;

const LARGEST_HEIGHT: u32 = 512;

/// What the pointer looks like where the window draws it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PointerTheme {
    /// `XCURSOR_THEME`. Without it, the theme is the one of the desktop.
    pub name: Option<String>,
    /// `XCURSOR_SIZE`: the height in logical pixels. Without it, the height is the one of
    /// the desktop.
    pub size: Option<u32>,
}

impl PointerTheme {
    pub(crate) fn new(variable: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            name: variable("XCURSOR_THEME"),
            size: variable("XCURSOR_SIZE")
                .map(|size| size.parse())
                .and_then(Result::ok),
        }
    }

    /// Fill in what the desktop is set to.
    pub(crate) fn or_desktop(&self, portal: &PortalSettings) -> Self {
        Self {
            name: self.name.clone().or_else(|| portal.cursor_theme.clone()),
            size: self.size.or(portal.cursor_size),
        }
    }

    /// The height of the pointer in logical pixels.
    pub(crate) fn height(&self) -> u32 {
        let size = self.size.filter(|size| *size > 0).unwrap_or(USUAL_HEIGHT);
        size.clamp(SMALLEST_HEIGHT, LARGEST_HEIGHT)
    }

    /// Load the picture of a shape whose height is closest to a number of pixels. `None` if
    /// neither the theme nor the one of the system has the shape.
    pub(crate) fn picture(&self, icon: CursorIcon, height: u32) -> Option<Image> {
        let own = self.name.as_deref().into_iter();
        own.chain([SYSTEM_THEME]).find_map(|theme| {
            let theme = CursorTheme::load(theme);
            let files = names(icon).iter().filter_map(|name| theme.load_icon(name));
            files
                .map(|file| read(&file))
                .filter_map(Result::ok)
                .find_map(|bytes| closest_picture(&bytes, height))
        })
    }
}

/// Find the picture that is closest to a height, and the larger of two that are as close. Of
/// a shape that moves, this is the first picture.
fn closest_picture(file: &[u8], height: u32) -> Option<Image> {
    let pictures = caught(|| parse_xcursor(file)).ok()??;
    pictures
        .into_iter()
        .filter(|picture| picture.size > 0)
        .min_by_key(|picture| (picture.size.abs_diff(height), picture.size < height))
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(MOST_BYTES).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The names that themes know a shape by: the one of CSS first, then those of the X
/// cursor font and of older themes.
pub(crate) fn names(icon: CursorIcon) -> &'static [&'static str] {
    match icon {
        CursorIcon::Default | CursorIcon::None => &["default", "left_ptr"],
        CursorIcon::ContextMenu => &["context-menu", "left_ptr"],
        CursorIcon::Help => &["help", "question_arrow"],
        CursorIcon::PointingHand => &["pointer", "hand2", "hand1"],
        CursorIcon::Progress => &["progress", "left_ptr_watch", "watch"],
        CursorIcon::Wait => &["wait", "watch"],
        CursorIcon::Cell => &["cell", "plus"],
        CursorIcon::Crosshair => &["crosshair", "cross"],
        CursorIcon::Text => &["text", "xterm"],
        CursorIcon::VerticalText => &["vertical-text", "text", "xterm"],
        CursorIcon::Alias => &["alias", "link", "hand2"],
        CursorIcon::Copy => &["copy", "plus"],
        CursorIcon::Move => &["move", "fleur"],
        CursorIcon::NoDrop => &["no-drop", "not-allowed", "crossed_circle"],
        CursorIcon::NotAllowed => &["not-allowed", "crossed_circle", "X_cursor"],
        CursorIcon::Grab => &["grab", "openhand", "hand1"],
        CursorIcon::Grabbing => &["grabbing", "closedhand", "fleur"],
        CursorIcon::AllScroll => &["all-scroll", "fleur"],
        CursorIcon::ResizeHorizontal => &["ew-resize", "sb_h_double_arrow"],
        CursorIcon::ResizeVertical => &["ns-resize", "sb_v_double_arrow"],
        CursorIcon::ResizeNeSw => &["nesw-resize", "fd_double_arrow", "sizing"],
        CursorIcon::ResizeNwSe => &["nwse-resize", "bd_double_arrow", "sizing"],
        CursorIcon::ResizeEast => &["e-resize", "right_side"],
        CursorIcon::ResizeSouthEast => &["se-resize", "bottom_right_corner"],
        CursorIcon::ResizeSouth => &["s-resize", "bottom_side"],
        CursorIcon::ResizeSouthWest => &["sw-resize", "bottom_left_corner"],
        CursorIcon::ResizeWest => &["w-resize", "left_side"],
        CursorIcon::ResizeNorthWest => &["nw-resize", "top_left_corner"],
        CursorIcon::ResizeNorth => &["n-resize", "top_side"],
        CursorIcon::ResizeNorthEast => &["ne-resize", "top_right_corner"],
        CursorIcon::ResizeColumn => &["col-resize", "sb_h_double_arrow"],
        CursorIcon::ResizeRow => &["row-resize", "sb_v_double_arrow"],
        CursorIcon::ZoomIn => &["zoom-in", "target"],
        CursorIcon::ZoomOut => &["zoom-out", "target"],
    }
}
