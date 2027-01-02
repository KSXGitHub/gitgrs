use crate::{panics::caught, pointer_theme::names, x11::display::Display};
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
