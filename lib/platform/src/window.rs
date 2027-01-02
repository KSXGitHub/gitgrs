use crate::{appearance::ThemePreference, scale::Scale};
use egui::{FontDefinitions, Pos2, Vec2};
use std::mem::take;

#[cfg(test)]
mod tests;

/// The side or the corner that a resize pulls at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResizeEdge {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

/// What a window is like during a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowState {
    /// In points.
    pub size: Vec2,
    pub scale: Scale,
    pub is_maximized: bool,
    pub is_focused: bool,
    /// Whether the window manager shows its own menu for a window.
    pub has_window_menu: bool,
    pub theme: ThemePreference,
    /// Whether the user turned animations off.
    pub reduces_motion: bool,
    /// The fonts that the desktop is set to, such as `Cantarell 11`.
    pub interface_font: Option<String>,
    pub monospace_font: Option<String>,
}

/// What an app asks of its window.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum WindowRequest {
    SetTitle(String),
    SetPrimarySelection(String),
    SetFonts(FontDefinitions),
    Minimize,
    ToggleMaximize,
    BeginMove,
    BeginResize(ResizeEdge),
    ShowWindowMenu(Pos2),
    Close,
}

/// The window that an app draws on, during a frame.
#[derive(Clone, Debug)]
pub struct Window {
    state: WindowState,
    requests: Vec<WindowRequest>,
}

impl Window {
    /// Make a window that exists for an app alone, which is enough to test the app.
    #[must_use]
    pub fn new(state: WindowState) -> Self {
        Self {
            state,
            requests: Vec::new(),
        }
    }

    /// Take what the app has asked for since the last call.
    pub fn take_requests(&mut self) -> Vec<WindowRequest> {
        take(&mut self.requests)
    }

    #[must_use]
    pub fn state(&self) -> &WindowState {
        &self.state
    }

    #[must_use]
    pub fn size(&self) -> Vec2 {
        self.state.size
    }

    #[must_use]
    pub fn is_maximized(&self) -> bool {
        self.state.is_maximized
    }

    #[must_use]
    pub fn is_focused(&self) -> bool {
        self.state.is_focused
    }

    #[must_use]
    pub fn theme_preference(&self) -> ThemePreference {
        self.state.theme
    }

    #[must_use]
    pub fn reduces_motion(&self) -> bool {
        self.state.reduces_motion
    }

    pub fn set_title(&mut self, title: impl Into<String>) {
        self.ask(WindowRequest::SetTitle(title.into()));
    }

    /// Offer a text to a click with the middle button. egui does this by itself for a
    /// text that is selected in it.
    pub fn set_primary_selection(&mut self, text: impl Into<String>) {
        self.ask(WindowRequest::SetPrimarySelection(text.into()));
    }

    /// Draw with other fonts from the next frame on. To be preferred to `Context::set_fonts`,
    /// after which letters with marks are still drawn from the fonts of before.
    pub fn set_fonts(&mut self, fonts: FontDefinitions) {
        self.ask(WindowRequest::SetFonts(fonts));
    }

    pub fn minimize(&mut self) {
        self.ask(WindowRequest::Minimize);
    }

    pub fn toggle_maximize(&mut self) {
        self.ask(WindowRequest::ToggleMaximize);
    }

    /// Let the user drag the window until the mouse button goes up. To be called when
    /// the button went down, as on a header bar.
    pub fn begin_move(&mut self) {
        self.ask(WindowRequest::BeginMove);
    }

    /// Let the user pull at an edge until the mouse button goes up. To be called when
    /// the button went down.
    pub fn begin_resize(&mut self, edge: ResizeEdge) {
        self.ask(WindowRequest::BeginResize(edge));
    }

    /// Show the menu of the window manager at a point of the window. Nothing happens
    /// without `WindowState::has_window_menu`.
    pub fn show_window_menu(&mut self, position: Pos2) {
        self.ask(WindowRequest::ShowWindowMenu(position));
    }

    /// Close the window after this frame, without asking `App::may_close`.
    pub fn close(&mut self) {
        self.ask(WindowRequest::Close);
    }

    fn ask(&mut self, request: WindowRequest) {
        self.requests.push(request);
    }
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            size: Vec2::new(1024.0, 720.0),
            scale: Scale::ONE,
            is_maximized: false,
            is_focused: true,
            has_window_menu: false,
            theme: ThemePreference::Unknown,
            reduces_motion: false,
            interface_font: None,
            monospace_font: None,
        }
    }
}
