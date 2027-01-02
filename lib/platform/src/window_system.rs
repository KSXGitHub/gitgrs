//! What the event loop needs of a window system, and what a window system tells it.

use crate::{
    appearance::{Appearance, PortalSettings},
    clipboard::{Paste, Pasted, Selection},
    error::PlatformError,
    handle::WindowHandle,
    keyboard::KeyState,
    pacer::RefreshRate,
    scale::Scale,
    units::PixelPosition,
    window::ResizeEdge,
};
use egui::{CursorIcon, ImeEvent, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use kbvm::lookup::LookupTable;
use rustix::{
    event::{PollFd, Timespec, poll},
    io::Errno,
};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

/// How long a closing window waits for another program to take the copied text.
pub(crate) const HANDOVER_PATIENCE: Duration = Duration::from_secs(1);

/// What a whole step of the wheel scrolls when a touchpad or a wheel makes it in parts.
const POINTS_PER_STEP: f32 = 40.0;

/// What happened to a window.
#[derive(Debug)]
pub(crate) enum WindowEvent {
    Input(InputEvent),
    FocusChanged(bool),
    /// The size or the state of the window is another one.
    StateChanged,
    /// The scale or the appearance that the desktop is set to may be another one.
    DesktopChanged,
    RefreshRateChanged(RefreshRate),
    /// The picture that was presented last is on the screen.
    PictureShown,
    /// The user wants the window to close.
    CloseRequested,
}

/// What the user does in a window.
#[derive(Debug)]
pub(crate) enum InputEvent {
    LayoutsChanged(Arc<LookupTable>),
    ModifiersChanged(Modifiers),
    KeyPressed(KeyState),
    KeyReleased(KeyState),
    Composed(ImeEvent),
    Pasted(Pasted),
    PointerMoved(PixelPosition),
    PointerLeft,
    ButtonPressed(PointerButton),
    ButtonReleased(PointerButton),
    /// The window system took a press over, which is no click then.
    ButtonTaken(PointerButton),
    Scrolled(ScrollDelta),
}

/// How far the content moves. Positive is down and right, as egui has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ScrollDelta {
    /// Whole steps of a wheel.
    Steps(Vec2),
    Points(Vec2),
}

impl ScrollDelta {
    /// Take steps of a wheel, whole ones or parts. `None` without any.
    pub(crate) fn of_steps(steps: Vec2) -> Option<Self> {
        if steps == Vec2::ZERO {
            return None;
        }
        Some(match steps == steps.round() {
            true => Self::Steps(steps),
            false => Self::Points(vec2(steps.x * POINTS_PER_STEP, steps.y * POINTS_PER_STEP)),
        })
    }
}

/// What the input method has to know of the text field that has the focus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextField {
    /// Where the text cursor is, in points.
    pub(crate) cursor: Rect,
    /// Whether the text is a password, which nobody may see or keep.
    pub(crate) is_secret: bool,
}

/// A window and its connection to a window system.
///
/// Nothing here waits for another program, except for `wait` and `close`.
pub(crate) trait WindowSystem {
    fn size(&self) -> PixelSize;

    /// The scale that the desktop asks for.
    fn scale(&self) -> Scale;

    fn is_maximized(&self) -> bool;

    /// Whether the user cannot see the window because it is minimised or on another
    /// workspace.
    fn is_hidden(&self) -> bool;

    fn has_window_menu(&self) -> bool;

    /// How the desktop wants windows to look, in its portal and elsewhere.
    fn appearance(&self, portal: &PortalSettings) -> Appearance;

    /// Take what the desktop is set to that is not for the app.
    fn follow_desktop(&mut self, _: &PortalSettings) {}

    /// The window as the desktop portal names it.
    /// <https://flatpak.github.io/xdg-desktop-portal/docs/window-identifiers.html>
    fn portal_name(&self) -> String;

    /// Let the window appear, once it has a picture.
    fn show(&mut self) -> Result<(), PlatformError>;

    /// Hide the window, and give the copied text away before it is gone.
    fn close(&mut self) -> Result<(), PlatformError>;

    /// Take what happened next. `None` if nothing did since the last call.
    fn next_event(&mut self) -> Result<Option<WindowEvent>, PlatformError>;

    /// Sleep until there are events or news, or until the time is up.
    fn wait(&mut self, news: &WindowHandle, timeout: Option<Duration>)
    -> Result<(), PlatformError>;

    /// When there is something to do even if no event comes.
    fn deadline(&self) -> Option<Instant>;

    /// Give up what another program has not answered in time.
    fn give_up_stalled(&mut self, now: Instant) -> Result<(), PlatformError>;

    /// Whether another picture can be shown now.
    fn is_ready(&self) -> bool;

    /// Note which areas of the canvas have changed.
    fn mark_stale(&mut self, areas: Vec<PixelRect>);

    /// Show the areas that have changed, or keep them for when the window is ready.
    fn present(&mut self, canvas: &Canvas) -> Result<(), PlatformError>;

    /// Note that the picture that was presented last has the current size.
    fn acknowledge_resize(&mut self) -> Result<(), PlatformError>;

    fn set_title(&mut self, title: &str) -> Result<(), PlatformError>;

    /// Follow a change of the scale. The window keeps its size in points if it can.
    fn rescale(&mut self, size: Vec2, scale: Scale) -> Result<(), PlatformError>;

    fn minimize(&mut self) -> Result<(), PlatformError>;

    fn toggle_maximize(&mut self) -> Result<(), PlatformError>;

    /// Have the window manager move the window with the pointer. Returns whether it does.
    fn begin_move(&mut self) -> Result<bool, PlatformError>;

    /// Have the window manager resize the window with the pointer. Returns whether it does.
    fn begin_resize(&mut self, edge: ResizeEdge) -> Result<bool, PlatformError>;

    /// Returns whether the window manager shows a menu.
    fn show_window_menu(&mut self, position: Pos2, scale: Scale) -> Result<bool, PlatformError>;

    /// Bring the window to the front and give it the focus.
    fn raise(&mut self) -> Result<(), PlatformError>;

    /// Help another window of this program to come to the front, if it takes that.
    fn lend_focus(&mut self, window: WindowHandle) {
        let _ = window;
    }

    /// Come to the front with what another window or program has lent, if it takes that.
    fn activate(&mut self, token: String) {
        let _ = token;
    }

    fn show_cursor(&mut self, icon: CursorIcon) -> Result<(), PlatformError>;

    /// Tell the input method what takes text. `None` if nothing does.
    fn set_text_field(&mut self, field: Option<TextField>, scale: Scale);

    /// Give up what is being composed, as when the user clicks elsewhere.
    fn interrupt_composition(&mut self);

    /// Offer a text to every program, this one included.
    fn offer(&mut self, selection: Selection, text: String) -> Result<(), PlatformError>;

    /// Ask for a text. It is returned if this window offers it, and otherwise arrives as
    /// an event, if at all.
    fn ask(&mut self, paste: Paste) -> Result<Option<Pasted>, PlatformError>;
}

/// Sleep until one of the sources has something, or until the time is up.
pub(crate) fn sleep(sources: &mut [PollFd<'_>], timeout: Option<Duration>) -> io::Result<()> {
    let timeout = timeout.map(Timespec::try_from).and_then(Result::ok);
    match poll(sources, timeout.as_ref()) {
        Ok(_) | Err(Errno::INTR) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn time_until(time: Instant) -> Duration {
    time.saturating_duration_since(Instant::now())
}
