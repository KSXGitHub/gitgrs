use crate::{
    pointer_theme::PointerTheme,
    wayland::{State, scale::SurfaceScale, serial::Serial},
};
use egui::CursorIcon;
use themed::ThemedCursor;
use wayland_client::{delegate_noop, protocol::wl_pointer::WlPointer};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};

mod themed;

#[cfg(test)]
mod tests;

/// The shape of the pointer over the window.
pub(crate) struct Cursor {
    artist: Artist,
    icon: CursorIcon,
    /// The event with which the pointer came into the window. `None` while it is outside.
    entered: Option<Serial>,
}

/// Who draws the shapes.
enum Artist {
    Compositor(WpCursorShapeDeviceV1),
    Window(ThemedCursor),
}

impl Cursor {
    pub(super) fn release(&mut self) {
        match &mut self.artist {
            Artist::Compositor(device) => device.destroy(),
            Artist::Window(themed) => themed.destroy(),
        }
    }

    /// The pointer has no shape until the window gives it one.
    pub(super) fn entered(&mut self, serial: Serial, pointer: &WlPointer) {
        self.entered = Some(serial);
        self.draw(pointer);
    }

    pub(super) fn left(&mut self) {
        self.entered = None;
    }

    pub(super) fn show(&mut self, icon: CursorIcon, pointer: &WlPointer) {
        if icon != self.icon {
            self.icon = icon;
            self.draw(pointer);
        }
    }

    pub(super) fn set_theme(&mut self, theme: PointerTheme, pointer: &WlPointer) {
        if let Artist::Window(themed) = &mut self.artist
            && themed.set_theme(theme)
        {
            self.draw(pointer);
        }
    }

    pub(super) fn set_scale(&mut self, scale: SurfaceScale, pointer: &WlPointer) {
        if let Artist::Window(themed) = &mut self.artist
            && themed.set_scale(scale)
        {
            self.draw(pointer);
        }
    }

    fn draw(&mut self, pointer: &WlPointer) {
        let Some(Serial(serial)) = self.entered else {
            return;
        };
        match (shape(self.icon), &mut self.artist) {
            (None, _) => pointer.set_cursor(serial, None, 0, 0),
            (Some(shape), Artist::Compositor(device)) => device.set_shape(serial, shape),
            (Some(_), Artist::Window(themed)) => themed.draw(self.icon, serial, pointer),
        }
    }
}

impl State {
    pub(in crate::wayland) fn new_cursor(&self, pointer: &WlPointer) -> Cursor {
        let artist = match &self.globals.cursors {
            Some(manager) => Artist::Compositor(manager.get_pointer(pointer, &self.queue, ())),
            None => Artist::Window(ThemedCursor::new(self)),
        };
        Cursor {
            artist,
            icon: CursorIcon::Default,
            entered: None,
        }
    }
}

/// `None` for no cursor at all.
fn shape(icon: CursorIcon) -> Option<Shape> {
    Some(match icon {
        CursorIcon::None => return None,
        CursorIcon::Default => Shape::Default,
        CursorIcon::ContextMenu => Shape::ContextMenu,
        CursorIcon::Help => Shape::Help,
        CursorIcon::PointingHand => Shape::Pointer,
        CursorIcon::Progress => Shape::Progress,
        CursorIcon::Wait => Shape::Wait,
        CursorIcon::Cell => Shape::Cell,
        CursorIcon::Crosshair => Shape::Crosshair,
        CursorIcon::Text => Shape::Text,
        CursorIcon::VerticalText => Shape::VerticalText,
        CursorIcon::Alias => Shape::Alias,
        CursorIcon::Copy => Shape::Copy,
        CursorIcon::Move => Shape::Move,
        CursorIcon::NoDrop => Shape::NoDrop,
        CursorIcon::NotAllowed => Shape::NotAllowed,
        CursorIcon::Grab => Shape::Grab,
        CursorIcon::Grabbing => Shape::Grabbing,
        CursorIcon::AllScroll => Shape::AllScroll,
        CursorIcon::ResizeHorizontal => Shape::EwResize,
        CursorIcon::ResizeVertical => Shape::NsResize,
        CursorIcon::ResizeNeSw => Shape::NeswResize,
        CursorIcon::ResizeNwSe => Shape::NwseResize,
        CursorIcon::ResizeEast => Shape::EResize,
        CursorIcon::ResizeSouthEast => Shape::SeResize,
        CursorIcon::ResizeSouth => Shape::SResize,
        CursorIcon::ResizeSouthWest => Shape::SwResize,
        CursorIcon::ResizeWest => Shape::WResize,
        CursorIcon::ResizeNorthWest => Shape::NwResize,
        CursorIcon::ResizeNorth => Shape::NResize,
        CursorIcon::ResizeNorthEast => Shape::NeResize,
        CursorIcon::ResizeColumn => Shape::ColResize,
        CursorIcon::ResizeRow => Shape::RowResize,
        CursorIcon::ZoomIn => Shape::ZoomIn,
        CursorIcon::ZoomOut => Shape::ZoomOut,
    })
}

delegate_noop!(State: WpCursorShapeManagerV1);
delegate_noop!(State: WpCursorShapeDeviceV1);
