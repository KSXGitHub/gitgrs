use crate::{panics::caught, x11::display::Display};
use egui::CursorIcon;
use x11rb::{
    NONE,
    connection::Connection,
    cursor::Handle,
    errors::{ConnectionError, ReplyOrIdError},
    protocol::xproto::{
        ChangeWindowAttributesAux, ConnectionExt, CreateGCAux, Cursor, Pixmap, Rectangle, Window,
    },
    resource_manager::Database,
};

#[cfg(test)]
mod tests;

/// The pointer shapes of the cursor theme, each loaded when it is first shown.
pub(crate) struct Cursors {
    /// `None` where the theme cannot be used.
    theme: Option<Handle>,
    loaded: Vec<(CursorIcon, Cursor)>,
    shown: CursorIcon,
}

impl Cursors {
    pub(crate) fn new(display: &Display, resources: &Database) -> Result<Self, ConnectionError> {
        let handle = Handle::new(&display.connection, display.screen, resources)?;
        Ok(Self {
            theme: handle.reply().ok(),
            loaded: Vec::new(),
            shown: CursorIcon::Default,
        })
    }

    pub(crate) fn show(
        &mut self,
        display: &Display,
        window: Window,
        icon: CursorIcon,
    ) -> Result<(), ConnectionError> {
        if icon == self.shown {
            return Ok(());
        }
        self.shown = icon;
        let cursor = self.cursor(display, icon);
        let attributes = ChangeWindowAttributesAux::new().cursor(cursor);
        display
            .connection
            .change_window_attributes(window, &attributes)?;
        Ok(())
    }

    fn cursor(&mut self, display: &Display, icon: CursorIcon) -> Cursor {
        if let Some((_, cursor)) = self.loaded.iter().find(|(loaded, _)| *loaded == icon) {
            return *cursor;
        }
        let cursor = match icon {
            CursorIcon::None => invisible_cursor(display).unwrap_or(NONE),
            _ => self.load(display, icon),
        };
        self.loaded.push((icon, cursor));
        cursor
    }

    /// `NONE`, which shows the cursor of the parent window, if the theme has nothing
    /// that fits. A damaged theme makes the loader panic.
    fn load(&self, display: &Display, icon: CursorIcon) -> Cursor {
        let Some(theme) = &self.theme else {
            return NONE;
        };
        names(icon)
            .iter()
            .filter_map(|name| {
                let load = || theme.load_cursor(&display.connection, name);
                caught(load).ok()?.ok()
            })
            .find(|cursor| *cursor != NONE)
            .unwrap_or(NONE)
    }
}

fn invisible_cursor(display: &Display) -> Result<Cursor, ReplyOrIdError> {
    let connection = &display.connection;
    let pixmap: Pixmap = connection.generate_id()?;
    connection.create_pixmap(1, pixmap, display.root, 1, 1)?;
    let gc = connection.generate_id()?;
    connection.create_gc(gc, pixmap, &CreateGCAux::new().foreground(0))?;
    let pixel = Rectangle {
        width: 1,
        height: 1,
        ..Rectangle::default()
    };
    connection.poly_fill_rectangle(pixmap, gc, &[pixel])?;
    let cursor = connection.generate_id()?;
    connection.create_cursor(cursor, pixmap, pixmap, 0, 0, 0, 0, 0, 0, 0, 0)?;
    connection.free_gc(gc)?;
    connection.free_pixmap(pixmap)?;
    Ok(cursor)
}

/// The names that themes know a shape by: the one of CSS first, then those of the X
/// cursor font and of older themes.
fn names(icon: CursorIcon) -> &'static [&'static str] {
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
