//! The life of one window: it waits for events, and draws a frame when one is wanted.

use crate::{
    app::App,
    appearance::PortalSettings,
    choice::{Offer, offers},
    error::PlatformError,
    fonts::{BackgroundFonts, InstalledFonts, mark_rasterizer},
    handle::WindowHandle,
    input::Input,
    keyboard::load_compose_file_in_background,
    options::WindowOptions,
    pacer::Pacer,
    panics::caught,
    portal::SettingsWatch,
    scale::Scale,
    wayland::WaylandWindow,
    window_system::{WindowSystem, time_until},
    x11::{Display, X11Window},
};
use egui::{Context, FontDefinitions};
use gitgrs_raster::Rasterizer;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

mod dispatch;
mod frame;
#[cfg(test)]
mod tests;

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
    let handle = WindowHandle::new().map_err(PlatformError::Wait)?;
    match connect(&options, &handle)? {
        Connected::X11(display) => {
            let mut window = X11Window::new(&display, &options)?;
            show(&mut window, options, handle, create)
        }
        Connected::Wayland(mut window) => show(&mut *window, options, handle, create),
    }
}

/// What it takes to show a window.
enum Connected {
    X11(Box<Display>),
    Wayland(Box<WaylandWindow>),
}

/// Connect to the first window system that can be reached. An error is that of the one that
/// comes first.
fn connect(options: &WindowOptions, handle: &WindowHandle) -> Result<Connected, PlatformError> {
    let mut first_failure = None;
    for offer in offers(&options.environment) {
        let connected = match offer {
            Offer::X11 => Display::connect(&options.environment)
                .map(Box::new)
                .map(Connected::X11),
            Offer::Wayland(socket) => WaylandWindow::new(socket, options, handle.clone())
                .map(Box::new)
                .map(Connected::Wayland),
        };
        match connected {
            Ok(connected) => return Ok(connected),
            Err(error) => first_failure.get_or_insert(error),
        };
    }
    Err(first_failure.unwrap_or(PlatformError::NoDisplay))
}

fn show<Application, Failure>(
    window: &mut dyn WindowSystem,
    options: WindowOptions,
    handle: WindowHandle,
    create: impl FnOnce(&Context, &WindowHandle) -> Result<Application, Failure>,
) -> Result<(), Failure>
where
    Application: App,
    Failure: From<PlatformError>,
{
    let context = Context::default();
    handle.serve_repaint_requests(&context);
    load_compose_file_in_background();
    let mut event_loop = EventLoop::new(window, options, context.clone(), handle.clone());
    let mut app = create(&context, &handle)?;
    event_loop.run(&mut app)?;
    Ok(())
}

/// How the window looks, and what it takes to draw a frame.
struct Painter {
    context: Context,
    fonts: BackgroundFonts,
    rasterizer: Rasterizer,
    scale: Scale,
    portal: PortalSettings,
    pacer: Pacer,
}

impl Painter {
    fn set_fonts(&mut self, definitions: FontDefinitions) {
        let marks = mark_rasterizer(definitions.clone(), self.fonts.clone());
        self.context.set_glyph_rasterizers(vec![marks]);
        self.context.set_fonts(definitions);
    }
}

struct EventLoop<'window> {
    system: &'window mut dyn WindowSystem,
    options: WindowOptions,
    handle: WindowHandle,
    painter: Painter,
    input: Input,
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

impl<'window> EventLoop<'window> {
    fn new(
        system: &'window mut dyn WindowSystem,
        options: WindowOptions,
        context: Context,
        handle: WindowHandle,
    ) -> Self {
        let scale = options.fixed_scale().unwrap_or_else(|| system.scale());
        let fonts = BackgroundFonts::new(InstalledFonts::of_system, handle.clone());
        context.set_font_providers(vec![Arc::new(fonts.clone())]);
        let mut painter = Painter {
            context,
            fonts,
            rasterizer: Rasterizer::new(system.size()),
            scale,
            portal: PortalSettings::default(),
            pacer: Pacer::new(),
        };
        painter.set_fonts(FontDefinitions::default());
        let settings = options
            .environment
            .session_bus
            .clone()
            .and_then(|bus| SettingsWatch::start(bus, handle.clone()).ok());
        Self {
            system,
            options,
            handle,
            painter,
            input: Input::new(scale),
            status: Status {
                opened: Instant::now(),
                is_focused: false,
                is_closing: false,
                has_panicked: false,
                _settings: settings,
            },
        }
    }

    fn run(&mut self, app: &mut dyn App) -> Result<(), PlatformError> {
        // The window appears with its content rather than with what was there before.
        self.draw(app)?;
        self.system.show()?;
        while !self.status.is_closing {
            // Before the events, one of which may bring a text that comes too late.
            self.system.give_up_stalled(Instant::now())?;
            while let Some(event) = self.system.next_event()? {
                self.dispatch(event, app)?;
            }
            self.take_news(app)?;
            let timeout = self.painter.pacer.next_start().map(time_until);
            if timeout == Some(Duration::ZERO) && self.system.is_ready() {
                self.draw(app)?;
                continue;
            }
            self.system.present(self.painter.rasterizer.canvas())?;
            let until_frame = timeout.filter(|_| self.system.is_ready());
            let until_deadline = self.system.deadline().map(time_until);
            let timeout = until_frame.into_iter().chain(until_deadline).min();
            self.system.wait(&self.handle, timeout)?;
        }
        self.system.close()
    }

    fn take_news(&mut self, app: &mut dyn App) -> Result<(), PlatformError> {
        let news = self.handle.take_news();
        if let Some(time) = news.frame_at {
            self.painter.pacer.want_frame_at(time);
        }
        if news.is_raised {
            self.system.raise()?;
        }
        for window in news.token_requests {
            self.system.lend_focus(window);
        }
        if let Some(token) = news.activation_token {
            self.system.activate(token);
        }
        if news.has_new_fonts {
            // egui forgets which characters no font was found for.
            let fonts = Arc::new(self.painter.fonts.clone());
            self.painter.context.set_font_providers(vec![fonts]);
        }
        if let Some(settings) = news.portal_settings {
            self.system.follow_desktop(&settings);
            self.painter.portal = settings;
            self.desktop_changed()?;
        }
        for link in news.failed_links {
            self.guarded(app, |app| app.link_failed(&link.uri, &link.reason));
            self.painter.pacer.want_frame_at(Instant::now());
        }
        Ok(())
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
        let fixed = self.options.fixed_scale();
        let scale = fixed.unwrap_or_else(|| self.system.scale());
        if scale != self.painter.scale {
            let size = self.size_in_points();
            self.painter.scale = scale;
            self.system.rescale(size, scale)?;
        }
        self.painter.pacer.want_frame_at(Instant::now());
        Ok(())
    }
}
