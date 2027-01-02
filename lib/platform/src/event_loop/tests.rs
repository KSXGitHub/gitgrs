use crate::{
    App, Environment, PlatformError, ThemePreference, Window, WindowHandle, WindowOptions,
    WindowState,
    dbus::{
        Body, Signal,
        fake::{ANSWERER, FakeBus},
    },
    run,
    window_system::sleep,
};
use egui::{Color32, FontDefinitions, FontFamily, FontId, InputState, OpenUrl, Pos2, Rect, Ui};
use gitgrs_fixture::XServer;
use pretty_assertions::assert_eq;
use rustix::event::{PollFd, PollFlags};
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(20);

fn options(server: &XServer) -> WindowOptions {
    WindowOptions {
        environment: Environment {
            display: Some(server.display().to_owned()),
            ..Environment::default()
        },
        ..WindowOptions::new("gitgrs-test", "Event loop")
    }
}

/// A window on a thread of its own.
struct Opened {
    thread: JoinHandle<Result<(), PlatformError>>,
    handles: Receiver<WindowHandle>,
}

impl Opened {
    fn new(options: WindowOptions, app: impl App + Send + 'static) -> Self {
        let (sender, handles) = channel();
        let show = move || {
            run(options, |_, handle| {
                sender.send(handle.clone()).unwrap();
                Ok::<_, PlatformError>(app)
            })
        };
        let thread = thread::Builder::new().spawn(show).unwrap();
        Self { thread, handles }
    }

    fn handle(&self) -> WindowHandle {
        self.handles.recv_timeout(PATIENCE).unwrap()
    }

    fn wait_for_end(self) {
        let start = Instant::now();
        while !self.thread.is_finished() {
            assert!(start.elapsed() < PATIENCE, "the window does not close");
            thread::sleep(Duration::from_millis(5));
        }
        self.thread.join().unwrap().unwrap();
    }
}

/// Tells the theme in every frame, and ends with the first dark one.
struct UntilDark(Sender<ThemePreference>);

impl App for UntilDark {
    fn frame(&mut self, _: &mut Ui, window: &mut Window) {
        let theme = window.state().theme;
        // The test may be over.
        let _ = self.0.send(theme);
        if theme == ThemePreference::Dark {
            window.close();
        }
    }
}

#[test]
fn a_window_follows_the_colour_scheme_of_the_portal() {
    let Some(server) = XServer::start() else {
        return;
    };
    let bus = FakeBus::start();
    let options = WindowOptions {
        environment: Environment {
            session_bus: Some(bus.address()),
            ..options(&server).environment
        },
        ..options(&server)
    };
    let (sender, themes) = channel();
    let window = Opened::new(options, UntilDark(sender));
    let mut peer = bus.accept();
    for _ in 0..2 {
        assert_eq!(peer.take_call().member, "AddMatch");
        peer.answer(&Body::new());
    }
    assert_eq!(peer.take_call().member, "ReadAll");
    peer.answer(&Body::new().options(&[]));
    assert_eq!(themes.recv_timeout(PATIENCE), Ok(ThemePreference::Unknown));
    let changed = Signal {
        sender: ANSWERER,
        path: "/org/freedesktop/portal/desktop",
        interface: "org.freedesktop.portal.Settings",
        member: "SettingChanged",
    };
    let dark = Body::new()
        .text("org.freedesktop.appearance")
        .text("color-scheme")
        .variant_number(1);
    peer.signal(changed, &dark);
    while themes.recv_timeout(PATIENCE).unwrap() != ThemePreference::Dark {}
    window.wait_for_end();
}

/// Tells in every frame what the window is like and what egui knows of it, and ends once the
/// window has the focus.
struct UntilFocused(Sender<(WindowState, InputState)>);

impl App for UntilFocused {
    fn frame(&mut self, ui: &mut Ui, window: &mut Window) {
        let state = window.state().clone();
        if state.is_focused {
            window.close();
        }
        // The test may be over.
        let _ = self.0.send((state, ui.input(Clone::clone)));
    }
}

/// A text cursor blinks only if egui takes the window for one that has the focus.
#[test]
fn egui_knows_what_the_window_is_like() {
    let Some(server) = XServer::start() else {
        return;
    };
    let (sender, frames) = channel();
    let window = Opened::new(options(&server), UntilFocused(sender));
    let first = frames.recv_timeout(PATIENCE).unwrap();
    assert!(!first.0.is_focused);
    window.handle().raise();
    window.wait_for_end();
    let last = frames.iter().last().unwrap();
    assert!(last.0.is_focused);
    // The first frame is drawn before the window appears.
    for ((state, known), is_hidden) in [(first, true), (last, false)] {
        let viewport = known.viewport();
        let area = Rect::from_min_size(Pos2::ZERO, state.size);
        assert_eq!(known.focused, state.is_focused);
        assert_eq!(viewport.focused, Some(state.is_focused));
        assert_eq!(viewport.native_pixels_per_point, Some(state.scale.factor()));
        assert_eq!(viewport.inner_rect, Some(area));
        assert_eq!(viewport.minimized, Some(is_hidden));
        assert_eq!(viewport.maximized, Some(state.is_maximized));
    }
}

/// Opens a link, and ends once it hears that this failed.
struct FollowsLink {
    is_open: bool,
    has_failed: bool,
    failures: Sender<[String; 2]>,
}

impl App for FollowsLink {
    fn frame(&mut self, ui: &mut Ui, window: &mut Window) {
        if !self.is_open {
            self.is_open = true;
            ui.ctx().open_url(OpenUrl::new_tab("https://example.org/"));
        }
        if self.has_failed {
            window.close();
        }
    }

    fn link_failed(&mut self, uri: &str, reason: &str) {
        self.has_failed = true;
        self.failures
            .send([uri, reason].map(str::to_owned))
            .unwrap();
    }
}

#[test]
fn an_app_hears_why_a_link_was_not_opened() {
    let Some(server) = XServer::start() else {
        return;
    };
    let (failures, heard) = channel();
    let app = FollowsLink {
        is_open: false,
        has_failed: false,
        failures,
    };
    let window = Opened::new(options(&server), app);
    let [uri, reason] = heard.recv_timeout(PATIENCE).unwrap();
    assert_eq!(uri, "https://example.org/");
    assert!(reason.contains("xdg-desktop-portal"), "{reason}");
    window.wait_for_end();
}

/// Tells of every frame, and ends when nobody listens any more.
struct UntilUnheard(Sender<()>);

impl App for UntilUnheard {
    fn frame(&mut self, _: &mut Ui, window: &mut Window) {
        if self.0.send(()).is_err() {
            window.close();
        }
    }
}

#[test]
fn a_window_that_nothing_happens_to_comes_to_rest() {
    let Some(server) = XServer::start() else {
        return;
    };
    let (sender, frames) = channel();
    let window = Opened::new(options(&server), UntilUnheard(sender));
    frames.recv_timeout(PATIENCE).unwrap();
    let start = Instant::now();
    while frames.recv_timeout(Duration::from_millis(300)).is_ok() {
        assert!(start.elapsed() < PATIENCE, "the window never stops drawing");
    }
    drop(frames);
    window.handle().wake();
    window.wait_for_end();
}

/// Otherwise a window that nothing happens to keeps a processor busy.
#[test]
fn sleep_lasts_until_the_time_is_up_or_there_is_news() {
    let handle = WindowHandle::new().unwrap();
    let sleep_for = |timeout| {
        let start = Instant::now();
        let mut sources = [PollFd::new(&handle, PollFlags::IN)];
        sleep(&mut sources, Some(timeout)).unwrap();
        start.elapsed()
    };
    let short = Duration::from_millis(50);
    assert!(sleep_for(short) >= short);
    handle.wake();
    assert!(sleep_for(PATIENCE) < PATIENCE);
}

/// Lays out a letter with a mark that Hack has and Ubuntu lacks. Tells in every frame how
/// high each picture is that it is drawn with, and asks for an interface in Hack after the
/// first one.
struct UntilHack(Sender<Vec<f32>>);

impl App for UntilHack {
    fn frame(&mut self, ui: &mut Ui, window: &mut Window) {
        let (text, font) = ("x\u{301}", FontId::proportional(14.0));
        let painter = ui.painter();
        let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
        let glyphs = galley.rows.iter().flat_map(|row| &row.row.glyphs);
        let heights = glyphs.map(|glyph| glyph.uv_rect.size.y);
        let heights: Vec<_> = heights.filter(|height| *height > 0.0).collect();
        let count = heights.len();
        // The test may be over.
        let _ = self.0.send(heights);
        if count > 1 {
            window.close();
        } else {
            let mut fonts = FontDefinitions::default();
            let hack = vec!["Hack".to_owned()];
            fonts.families.insert(FontFamily::Proportional, hack);
            window.set_fonts(fonts);
        }
    }
}

/// A letter is drawn as one picture as long as its font lacks a mark of it.
#[test]
fn a_window_draws_letters_with_the_marks_that_its_font_lacks() {
    let Some(server) = XServer::start() else {
        return;
    };
    let (sender, heights) = channel();
    let window = Opened::new(options(&server), UntilHack(sender));
    let joined = heights.recv_timeout(PATIENCE).unwrap();
    window.wait_for_end();
    let apart = heights.iter().last().unwrap();
    assert!(joined.len() == 1 && apart.len() == 2);
    assert!(joined[0] > apart[0], "the mark is above the letter");
}
