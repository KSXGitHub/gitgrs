//! A window on an X server.

pub(crate) use display::Display;

use crate::{
    appearance::{Appearance, PortalSettings},
    clipboard::{Paste, Pasted, Selection},
    error::PlatformError,
    handle::WindowHandle,
    options::WindowOptions,
    scale::Scale,
    units::pixel_size,
    window::ResizeEdge,
    window_system::{InputEvent, WindowEvent, WindowSystem, sleep, time_until},
};
use clipboard::Clipboard;
use cursor::Cursors;
use desktop::Desktop;
use devices::{keyboard_layouts, pointer_scrolling, watch_keyboard, watch_scrolling};
use egui::{CursorIcon, Pos2, Rect, Vec2};
use gitgrs_raster::{Canvas, PixelRect, PixelSize};
use ime::Ime;
use monitors::watch_refresh_rate;
use pointer::Pointer;
use presenter::Presenter;
use rustix::event::{PollFd, PollFlags};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use surface::Surface;
use x11rb::connection::Connection;

mod clipboard;
mod cursor;
mod desktop;
mod devices;
mod display;
mod events;
mod ime;
mod monitors;
mod pointer;
mod preedit;
mod presenter;
mod scroll;
mod surface;
mod xsettings;

/// How long a closing window waits for the clipboard manager to take the copied text.
const HANDOVER_PATIENCE: Duration = Duration::from_secs(1);

pub(crate) struct X11Window<'display> {
    display: &'display Display,
    desktop: Desktop<'display>,
    surface: Surface<'display>,
    presenter: Presenter<'display>,
    cursors: Cursors,
    pointer: Pointer,
    ime: Ime<'display>,
    clipboard: Clipboard<'display>,
    min_size: Vec2,
    /// What the event loop has not been told yet.
    events: VecDeque<WindowEvent>,
}

impl<'display> X11Window<'display> {
    /// Create the window without showing it.
    pub(crate) fn new(
        display: &'display Display,
        options: &WindowOptions,
    ) -> Result<Self, PlatformError> {
        let desktop = Desktop::new(display)?;
        let scale = options.fixed_scale().unwrap_or_else(|| desktop.scale());
        let surface = Surface::new(display, options, scale)?;
        let window = surface.window();
        watch_keyboard(display)?;
        watch_scrolling(display, window)?;
        let refresh_rate = watch_refresh_rate(display)?;
        let layouts = Arc::new(keyboard_layouts(display));
        let input_method = options.environment.input_method.clone();
        Ok(Self {
            display,
            surface,
            presenter: Presenter::new(display, window)?,
            cursors: Cursors::new(display, desktop.resources())?,
            desktop,
            pointer: Pointer::new(pointer_scrolling(display)?),
            ime: Ime::new(display, window, input_method)?,
            clipboard: Clipboard::new(display, options.clipboard_patience)?,
            min_size: options.min_size,
            events: VecDeque::from([
                WindowEvent::RefreshRateChanged(refresh_rate),
                WindowEvent::Input(InputEvent::LayoutsChanged(layouts)),
            ]),
        })
    }
}

impl WindowSystem for X11Window<'_> {
    fn size(&self) -> PixelSize {
        self.surface.size()
    }

    fn scale(&self) -> Scale {
        self.desktop.scale()
    }

    fn is_maximized(&self) -> bool {
        self.surface.is_maximized()
    }

    fn is_hidden(&self) -> bool {
        self.surface.is_hidden()
    }

    fn has_window_menu(&self) -> bool {
        self.surface.has_window_menu()
    }

    fn appearance(&self, portal: &PortalSettings) -> Appearance {
        self.desktop.appearance(portal)
    }

    fn portal_name(&self) -> String {
        format!("x11:{:x}", self.surface.window())
    }

    fn show(&mut self) -> Result<(), PlatformError> {
        Ok(self.surface.map()?)
    }

    fn close(&mut self) -> Result<(), PlatformError> {
        self.surface.unmap()?;
        self.clipboard.begin_handover()?;
        let connection = &self.display.connection;
        let deadline = Instant::now().checked_add(HANDOVER_PATIENCE);
        while self.clipboard.is_handing_over() {
            connection.flush()?;
            if let Some(event) = connection.poll_for_event()? {
                self.clipboard.handle(&event)?;
                continue;
            }
            let Some(patience) = deadline.map(time_until).filter(|left| !left.is_zero()) else {
                break;
            };
            let mut source = [PollFd::new(connection.stream(), PollFlags::IN)];
            if sleep(&mut source, Some(patience)).is_err() {
                break;
            }
        }
        connection.flush()?;
        Ok(())
    }

    fn next_event(&mut self) -> Result<Option<WindowEvent>, PlatformError> {
        while self.events.is_empty() {
            let Some(event) = self.display.connection.poll_for_event()? else {
                return Ok(None);
            };
            self.translate(&event)?;
        }
        Ok(self.events.pop_front())
    }

    fn wait(
        &mut self,
        news: &WindowHandle,
        timeout: Option<Duration>,
    ) -> Result<(), PlatformError> {
        let connection = &self.display.connection;
        connection.flush()?;
        // Events may have come in while the requests went out.
        if let Some(event) = connection.poll_for_event()? {
            return self.translate(&event);
        }
        let mut sources = [
            PollFd::new(connection.stream(), PollFlags::IN),
            PollFd::new(news, PollFlags::IN),
        ];
        sleep(&mut sources, timeout).map_err(PlatformError::Wait)
    }

    fn deadline(&self) -> Option<Instant> {
        self.clipboard.deadline()
    }

    fn give_up_stalled(&mut self, now: Instant) -> Result<(), PlatformError> {
        Ok(self.clipboard.give_up_stalled(now)?)
    }

    fn is_ready(&self) -> bool {
        self.presenter.is_ready()
    }

    fn mark_stale(&mut self, areas: Vec<PixelRect>) {
        self.presenter.mark_stale(areas);
    }

    fn present(&mut self, canvas: &Canvas) -> Result<(), PlatformError> {
        self.presenter.present(canvas)
    }

    fn acknowledge_resize(&mut self) -> Result<(), PlatformError> {
        Ok(self.surface.acknowledge_resize()?)
    }

    fn set_title(&mut self, title: &str) -> Result<(), PlatformError> {
        Ok(self.surface.set_title(title)?)
    }

    fn rescale(&mut self, size: Vec2, scale: Scale) -> Result<(), PlatformError> {
        self.surface.set_min_size(self.min_size, scale)?;
        if !self.surface.is_maximized() {
            self.surface.resize(pixel_size(size, scale))?;
        }
        Ok(())
    }

    fn minimize(&mut self) -> Result<(), PlatformError> {
        Ok(self.surface.minimize()?)
    }

    fn toggle_maximize(&mut self) -> Result<(), PlatformError> {
        Ok(self.surface.toggle_maximize()?)
    }

    fn begin_move(&mut self) -> Result<bool, PlatformError> {
        Ok(self.surface.begin_move()?)
    }

    fn begin_resize(&mut self, edge: ResizeEdge) -> Result<bool, PlatformError> {
        Ok(self.surface.begin_resize(edge)?)
    }

    fn show_window_menu(&mut self, position: Pos2, scale: Scale) -> Result<bool, PlatformError> {
        Ok(self.surface.show_window_menu(position, scale)?)
    }

    fn raise(&mut self) -> Result<(), PlatformError> {
        Ok(self.surface.raise()?)
    }

    fn show_cursor(&mut self, icon: CursorIcon) -> Result<(), PlatformError> {
        let window = self.surface.window();
        Ok(self.cursors.show(self.display, window, icon)?)
    }

    fn set_text_cursor(&mut self, cursor: Option<Rect>, scale: Scale) {
        let position = cursor.map(|cursor| cursor.left_bottom());
        self.ime.set_cursor(position, scale);
    }

    fn interrupt_composition(&mut self) {
        self.ime.interrupt();
    }

    fn offer(&mut self, selection: Selection, text: String) -> Result<(), PlatformError> {
        Ok(self.clipboard.offer(selection, text)?)
    }

    fn ask(&mut self, paste: Paste) -> Result<Option<Pasted>, PlatformError> {
        self.clipboard.ask(paste)
    }
}
