//! The life of one window: it waits for events, and draws a frame when one is wanted.

use crate::{
    app::App,
    appearance::Appearance,
    clipboard::Clipboard,
    cursor::Cursors,
    desktop::Desktop,
    devices::{keyboard_layouts, pointer_scrolling, watch_keyboard, watch_scrolling},
    display::{Display, unless_lost},
    error::PlatformError,
    fonts::{BackgroundFonts, InstalledFonts},
    handle::WindowHandle,
    ime::Ime,
    input::Input,
    keyboard::load_compose_file_in_background,
    options::WindowOptions,
    pacer::{Pacer, RefreshRate},
    panics::caught,
    portal::SettingsWatch,
    presenter::Presenter,
    scale::Scale,
    surface::Surface,
    units::pixel_size,
};
use egui::Context;
use gitgrs_raster::Rasterizer;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use x11rb::{
    connection::{Connection, RequestConnection},
    errors::ConnectionError,
    protocol::randr::{self, ConnectionExt as _},
};

mod dispatch;
mod frame;
#[cfg(test)]
mod tests;

/// How long a closing window waits for the clipboard manager to take the copied text.
const HANDOVER_PATIENCE: Duration = Duration::from_secs(1);

/// Show a window, and return when it has closed.
///
/// The window lives on this thread. Several windows take several threads.
pub fn run<Application, Failure>(
    options: WindowOptions,
    create: impl FnOnce(&Context, &WindowHandle) -> Result<Application, Failure>,
) -> Result<(), Failure>
where
    Application: App,
    Failure: From<PlatformError>,
{
    let display = Display::connect(&options.environment)?;
    let handle = WindowHandle::new().map_err(PlatformError::Wait)?;
    let context = Context::default();
    handle.serve_repaint_requests(&context);
    load_compose_file_in_background();
    let mut event_loop = EventLoop::new(&display, options, context.clone(), handle.clone())?;
    let mut app = create(&context, &handle)?;
    event_loop.run(&mut app)?;
    Ok(())
}

/// How the window looks, and what it takes to put a frame on the screen.
struct Painter<'display> {
    context: Context,
    fonts: BackgroundFonts,
    rasterizer: Rasterizer,
    presenter: Presenter<'display>,
    cursors: Cursors,
    scale: Scale,
    appearance: Appearance,
    pacer: Pacer,
}

struct EventLoop<'display> {
    display: &'display Display,
    options: WindowOptions,
    handle: WindowHandle,
    desktop: Desktop<'display>,
    surface: Surface<'display>,
    painter: Painter<'display>,
    input: Input,
    ime: Ime<'display>,
    clipboard: Clipboard<'display>,
    status: Status,
}

struct Status {
    opened: Instant,
    is_focused: bool,
    is_closing: bool,
    /// Whether the last frame did.
    has_panicked: bool,
    /// `None` where the desktop cannot be asked.
    _settings: Option<SettingsWatch>,
}

impl<'display> EventLoop<'display> {
    fn new(
        display: &'display Display,
        options: WindowOptions,
        context: Context,
        handle: WindowHandle,
    ) -> Result<Self, PlatformError> {
        let desktop = Desktop::new(display)?;
        let scale = fixed_scale(&options).unwrap_or_else(|| desktop.scale());
        let surface = Surface::new(display, &options, scale)?;
        let window = surface.window();
        watch_keyboard(display)?;
        watch_scrolling(display, window)?;
        let mut pacer = Pacer::new();
        pacer.set_refresh_rate(watch_refresh_rate(display)?);
        let fonts = BackgroundFonts::new(InstalledFonts::of_system, handle.clone());
        context.set_font_providers(vec![Arc::new(fonts.clone())]);
        let painter = Painter {
            context,
            fonts,
            rasterizer: Rasterizer::new(surface.size()),
            presenter: Presenter::new(display, window)?,
            cursors: Cursors::new(display, desktop.resources())?,
            scale,
            appearance: desktop.appearance(),
            pacer,
        };
        let input = Input::new(
            keyboard_layouts(display),
            pointer_scrolling(display)?,
            scale,
        );
        let ime = Ime::new(display, window, options.environment.input_method.clone())?;
        let clipboard = Clipboard::new(display, options.clipboard_patience)?;
        let settings = options
            .environment
            .session_bus
            .clone()
            .and_then(|bus| SettingsWatch::start(bus, handle.clone()).ok());
        Ok(Self {
            display,
            options,
            handle,
            desktop,
            surface,
            painter,
            input,
            ime,
            clipboard,
            status: Status {
                opened: Instant::now(),
                is_focused: false,
                is_closing: false,
                has_panicked: false,
                _settings: settings,
            },
        })
    }

    fn run(&mut self, app: &mut dyn App) -> Result<(), PlatformError> {
        // The window appears with its content rather than with what was there before.
        self.draw(app)?;
        self.surface.map()?;
        while !self.status.is_closing {
            // Before the events, one of which may bring a text that comes too late.
            self.clipboard.give_up_stalled(Instant::now())?;
            self.take_events(app)?;
            self.take_news(app)?;
            let timeout = self.painter.pacer.next_start().map(time_until);
            if timeout == Some(Duration::ZERO) && self.painter.presenter.is_ready() {
                self.draw(app)?;
                continue;
            }
            self.painter
                .presenter
                .present(self.painter.rasterizer.canvas())?;
            let until_frame = timeout.filter(|_| self.painter.presenter.is_ready());
            let until_deadline = self.clipboard.deadline().map(time_until);
            let timeout = until_frame.into_iter().chain(until_deadline).min();
            self.wait(app, timeout)?;
        }
        self.close()
    }

    fn take_events(&mut self, app: &mut dyn App) -> Result<(), PlatformError> {
        while let Some(event) = self.display.connection.poll_for_event()? {
            self.dispatch(&event, app)?;
        }
        Ok(())
    }

    fn take_news(&mut self, app: &mut dyn App) -> Result<(), PlatformError> {
        let news = self.handle.take_news();
        if let Some(time) = news.frame_at {
            self.painter.pacer.want_frame_at(time);
        }
        if news.is_raised {
            self.surface.raise()?;
        }
        if news.has_new_fonts {
            // egui forgets which characters no font was found for.
            let fonts = Arc::new(self.painter.fonts.clone());
            self.painter.context.set_font_providers(vec![fonts]);
        }
        if let Some(settings) = news.portal_settings {
            self.desktop.set_portal_settings(settings);
            self.desktop_changed()?;
        }
        for link in news.failed_links {
            self.guarded(app, |app| app.link_failed(&link.uri, &link.reason));
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
    }

    /// Sleep until there are events or news, or until the time is up.
    fn wait(&mut self, app: &mut dyn App, timeout: Option<Duration>) -> Result<(), PlatformError> {
        let connection = &self.display.connection;
        connection.flush()?;
        // Events may have come in while the requests went out.
        if let Some(event) = connection.poll_for_event()? {
            return self.dispatch(&event, app);
        }
        let timeout = timeout.map(Timespec::try_from).and_then(Result::ok);
        let mut sources = [
            PollFd::new(connection.stream(), PollFlags::IN),
            PollFd::new(&self.handle, PollFlags::IN),
        ];
        match poll(&mut sources, timeout.as_ref()) {
            Ok(_) | Err(Errno::INTR) => Ok(()),
            Err(error) => Err(PlatformError::Wait(error.into())),
        }
    }

    /// Run a method of the app, and report a panic to the app itself.
    fn guarded<Output>(
        &self,
        app: &mut dyn App,
        operation: impl FnOnce(&mut dyn App) -> Output,
    ) -> Option<Output> {
        match caught(|| operation(app)) {
            Ok(output) => Some(output),
            Err(message) => {
                // An app that cannot even say that it panicked has to go on without.
                let _ = caught(|| app.frame_panicked(&message));
                None
            }
        }
    }

    fn desktop_changed(&mut self) -> Result<(), PlatformError> {
        self.painter.appearance = self.desktop.appearance();
        let scale = fixed_scale(&self.options).unwrap_or_else(|| self.desktop.scale());
        if scale != self.painter.scale {
            let size = self.size_in_points();
            self.painter.scale = scale;
            self.surface.set_min_size(self.options.min_size, scale)?;
            if !self.surface.is_maximized() {
                self.surface.resize(pixel_size(size, scale))?;
            }
        }
        self.painter.pacer.want_frame_at(Instant::now());
        Ok(())
    }

    /// Hide the window, and give the copied text away before it is gone.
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
            let timeout = Timespec::try_from(patience).ok();
            let mut source = [PollFd::new(connection.stream(), PollFlags::IN)];
            if poll(&mut source, timeout.as_ref()).is_err_and(|error| error != Errno::INTR) {
                break;
            }
        }
        connection.flush()?;
        Ok(())
    }
}

fn time_until(time: Instant) -> Duration {
    time.saturating_duration_since(Instant::now())
}

/// The scale that the user chose, if any. Otherwise the window follows the desktop.
fn fixed_scale(options: &WindowOptions) -> Option<Scale> {
    options.scale_override.or(options.environment.scale)
}

/// Find the rate of the fastest monitor, and ask to be told when the monitors change.
fn watch_refresh_rate(display: &Display) -> Result<RefreshRate, ConnectionError> {
    let connection = &display.connection;
    let extension = connection.extension_information(randr::X11_EXTENSION_NAME)?;
    if extension.is_none() {
        return Ok(RefreshRate::DEFAULT);
    }
    let changes = randr::NotifyMask::SCREEN_CHANGE;
    connection.randr_select_input(display.root, changes)?;
    refresh_rate(display)
}

fn refresh_rate(display: &Display) -> Result<RefreshRate, ConnectionError> {
    let connection = &display.connection;
    let resources = connection
        .randr_get_screen_resources_current(display.root)?
        .reply();
    let Some(resources) = unless_lost(resources)? else {
        return Ok(RefreshRate::DEFAULT);
    };
    let mut used = Vec::new();
    for crtc in &resources.crtcs {
        let info = connection
            .randr_get_crtc_info(*crtc, resources.config_timestamp)?
            .reply();
        used.extend(unless_lost(info)?.map(|info| info.mode));
    }
    Ok(resources
        .modes
        .iter()
        .filter(|mode| used.contains(&mode.id))
        .filter_map(|mode| RefreshRate::from_timings(mode.dot_clock, mode.htotal, mode.vtotal))
        .reduce(RefreshRate::max)
        .unwrap_or(RefreshRate::DEFAULT))
}
