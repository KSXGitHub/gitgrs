//! One window: what the app asks of the window system, and what that says to the app.

use crate::{
    edge,
    font::{FontNews, Fonts},
    windows::{Problem, Seat, WindowError},
};
use egui::{ColorImage, Context, OpenUrl, Ui, vec2};
use gitgrs_picture::{Bitmap, Format};
use gitgrs_platform::{
    App as PlatformApp, Environment, Portal, PortalError, ThemePreference, Window, WindowHandle,
    WindowOptions, run,
};
use gitgrs_settings::Files;
use gitgrs_ui::{App, Start, WindowCommand, WindowInfo};
use gitgrs_worker::{Spawner, Task, Waker};
use std::{
    iter::successors,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::Arc,
};

const ICON: &[u8] = include_bytes!("../../../assets/gitgrs.svg");
/// The side of the smallest icon, in pixels.
const SMALLEST_ICON: u32 = 16;

/// A file could ask for a zoom at which nothing can be read or clicked.
const LEAST_ZOOM: f32 = 0.5;
const MOST_ZOOM: f32 = 4.0;

/// For how many seconds the size has to stay the same before it is kept.
const PAUSE: f64 = 0.5;

/// Show a window on the display of the user, and return when it has closed.
pub(crate) fn show(start: Start, seat: Seat<WindowHandle>) -> Result<(), WindowError> {
    let options = options(&seat.files);
    let environment = options.environment.clone();
    run(options, |context, handle| {
        seat.take(handle.clone());
        AppWindow::new(context, start, seat, &environment)
    })
}

/// A window as large as the last one.
fn options(files: &Files) -> WindowOptions {
    let last = files.window.get();
    WindowOptions {
        size: vec2(last.width, last.height),
        min_size: vec2(640.0, 400.0),
        is_maximized: last.is_maximized,
        icons: icons(),
        environment: Environment {
            prefers_wayland: files.preferences.get().general.prefer_wayland,
            ..Environment::of_process()
        },
        ..WindowOptions::new("gitgrs", "gitgrs")
    }
}

/// The picture of the program in several sizes.
fn icons() -> Vec<ColorImage> {
    let drawn = Bitmap::decode(ICON, Format::Drawing).ok();
    let sizes = successors(drawn, |larger| {
        (larger.width() > SMALLEST_ICON).then(|| larger.halved())
    });
    let image = |bitmap: Bitmap| {
        let side = |pixels: u32| usize::try_from(pixels).unwrap_or_default();
        let size = [side(bitmap.width()), side(bitmap.height())];
        ColorImage::from_rgba_premultiplied(size, bitmap.pixels().as_flattened())
    };
    sizes.map(image).collect()
}

struct AppWindow<Handle> {
    app: App,
    seat: Seat<Handle>,
    spawner: Spawner,
    fonts: Fonts,
    portal: Portal,
    /// The files that the desktop is asked to open.
    opening: Vec<Task<(), PortalError>>,
    /// The repository that the other windows know of.
    repository: Option<PathBuf>,
    size: Size,
    /// When to keep a size that is not in the files yet.
    due: Option<f64>,
}

/// What the next window starts with.
#[derive(Clone, Copy, PartialEq)]
struct Size {
    width: f32,
    height: f32,
    is_maximized: bool,
    zoom: f32,
}

impl<Handle> AppWindow<Handle> {
    fn new(
        context: &Context,
        start: Start,
        seat: Seat<Handle>,
        environment: &Environment,
    ) -> Result<Self, WindowError> {
        let last = seat.files.window.get();
        context.set_zoom_factor(last.zoom.clamp(LEAST_ZOOM, MOST_ZOOM));
        let waker = context.clone();
        let waker = Waker::new(move || waker.request_repaint());
        let repository = start.repository.clone();
        let mut app = App::new(context, Arc::clone(&seat.files), start)?;
        for Problem { title, text } in &seat.problems {
            app.warn(title, text);
        }
        Ok(Self {
            app,
            seat,
            spawner: Spawner::new(NonZeroUsize::MIN, waker)?,
            fonts: Fonts::default(),
            portal: Portal::new(environment),
            opening: Vec::new(),
            repository,
            size: Size {
                width: last.width,
                height: last.height,
                is_maximized: last.is_maximized,
                zoom: context.zoom_factor(),
            },
            due: None,
        })
    }

    fn obey(&mut self, command: WindowCommand, ui: &Ui, window: &mut Window) {
        match command {
            WindowCommand::SetTitle(title) => window.set_title(title),
            WindowCommand::Minimize => window.minimize(),
            WindowCommand::ToggleMaximize => window.toggle_maximize(),
            WindowCommand::Close => window.close(),
            WindowCommand::Quit => self.seat.quit(),
            WindowCommand::BeginMove => window.begin_move(),
            WindowCommand::ShowMenu => {
                let position = ui.input(|input| input.pointer.latest_pos());
                window.show_window_menu(position.unwrap_or_default());
            }
            WindowCommand::Open(start) => self.seat.open(start),
            WindowCommand::OpenUri(uri) => ui.open_url(OpenUrl::new_tab(uri)),
            WindowCommand::OpenFile(path) => self.ask(move |portal| portal.open_file(&path)),
            WindowCommand::ShowFile(path) => self.ask(move |portal| show_file(portal, &path)),
            WindowCommand::SetPrimarySelection(text) => window.set_primary_selection(text),
            WindowCommand::ListTextFonts => self.fonts.list(&self.spawner),
            WindowCommand::UseTextFont(family) => self.fonts.prefer(family),
        }
    }

    /// Ask the desktop for something, and wait for the answer on another thread.
    fn ask(&mut self, request: impl FnOnce(&Portal) -> Result<(), PortalError> + Send + 'static) {
        let portal = self.portal.clone();
        let job = self.spawner.spawn_waiting(move |_, _| request(&portal));
        self.opening.push(job);
    }

    /// Tell the user what could not be opened.
    fn poll_openings(&mut self) {
        let mut failures = Vec::new();
        self.opening.retain_mut(|opening| match opening.poll() {
            None => true,
            Some(result) => {
                failures.extend(result.err());
                false
            }
        });
        for failure in failures {
            self.app.report("It could not be opened", &failure);
        }
    }

    /// Take note of the size of the window, and keep it once it has stopped changing. The
    /// end of the program is too late for that, because a signal can end it at any time.
    fn follow_size(&mut self, context: &Context, window: &Window) {
        let now = context.input(|input| input.time);
        let before = self.size;
        self.measure(context, window);
        if self.size != before {
            self.due = Some(now + PAUSE);
        }
        match self.due {
            Some(due) if now < due => {
                #[expect(clippy::cast_possible_truncation, reason = "it is less than a second")]
                context.request_repaint_after_secs((due - now) as f32);
            }
            Some(_) => self.keep_size(),
            None => {}
        }
    }

    /// Put the size into the files, which are written soon after that.
    fn keep_size(&mut self) {
        self.due = None;
        let size = self.size;
        self.seat.files.window.update(move |window| {
            (window.width, window.height) = (size.width, size.height);
            window.is_maximized = size.is_maximized;
            window.zoom = size.zoom;
        });
    }

    fn measure(&mut self, context: &Context, window: &Window) {
        self.size.zoom = context.zoom_factor();
        self.size.is_maximized = window.is_maximized();
        if !window.is_maximized() {
            (self.size.width, self.size.height) = (window.size() * self.size.zoom).into();
        }
    }
}

/// Show a file in the file manager, or the directory that it was in.
fn show_file(portal: &Portal, file: &Path) -> Result<(), PortalError> {
    match file.parent() {
        Some(directory) if !file.exists() => portal.open_file(directory),
        _ => portal.open_directory(file),
    }
}

fn info(window: &Window) -> WindowInfo {
    WindowInfo {
        is_maximized: window.is_maximized(),
        is_focused: window.is_focused(),
        prefers_dark: match window.theme_preference() {
            ThemePreference::Dark => Some(true),
            ThemePreference::Light => Some(false),
            ThemePreference::Unknown => None,
        },
        reduces_motion: window.reduces_motion(),
    }
}

impl<Handle> PlatformApp for AppWindow<Handle> {
    fn frame(&mut self, ui: &mut Ui, window: &mut Window) {
        self.follow_size(ui.ctx(), window);
        self.fonts.follow(window.state());
        for news in self.fonts.poll(ui.ctx(), &self.spawner) {
            match news {
                FontNews::Families(families) => self.app.offer_text_fonts(ui.ctx(), families),
                FontNews::Judged(problem) => self.app.judge_text_font(ui.ctx(), problem),
            }
        }
        self.poll_openings();
        for command in self.app.frame(ui, info(window)) {
            self.obey(command, ui, window);
        }
        edge::react(ui, window);
        let repository = self.app.repository();
        // Until then, the window counts as one of the repository that it is about to show.
        if !self.app.is_opening() && self.repository != repository {
            self.seat.shows(repository.clone());
            self.repository = repository;
        }
        if self.seat.is_quitting() {
            window.close();
        }
    }

    fn frame_panicked(&mut self, message: &str) {
        self.app
            .report("Something in gitgrs went wrong", &message.to_owned());
    }

    fn link_failed(&mut self, uri: &str, reason: &str) {
        self.app
            .report(format!("{uri} could not be opened"), &reason.to_owned());
    }
}

impl<Handle> Drop for AppWindow<Handle> {
    fn drop(&mut self) {
        self.keep_size();
    }
}

#[cfg(test)]
mod tests;
