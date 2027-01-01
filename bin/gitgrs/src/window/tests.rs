use super::{AppWindow, icons};
use crate::windows::testing::{Others, seat};
use egui::{
    ColorImage, Context, Event, Key, Modifiers, OutputCommand, PlatformOutput, RawInput, Rect,
    Shape, Vec2, vec2,
};
use gitgrs_fixture::Fixture;
use gitgrs_platform::{App as _, Environment, ThemePreference, Window, WindowRequest, WindowState};
use gitgrs_settings::Files;
use gitgrs_ui::{Start, WindowCommand};
use pretty_assertions::assert_eq;
use std::{
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

const PATIENCE: Duration = Duration::from_secs(20);

/// An app in a window that nobody sees.
struct Desk {
    _directory: TempDir,
    files: Arc<Files>,
    context: Context,
    window: Window,
    app: AppWindow<()>,
    others: Others,
    /// What the frames have asked for.
    requests: Vec<WindowRequest>,
    links: Vec<String>,
    texts: Vec<String>,
}

fn texts(shape: &Shape) -> Vec<String> {
    match shape {
        Shape::Text(text) => vec![text.galley.text().to_owned()],
        Shape::Vec(shapes) => shapes.iter().flat_map(texts).collect(),
        _ => Vec::new(),
    }
}

impl Desk {
    fn open(repository: Option<PathBuf>, problems: &[&str]) -> Self {
        let directory = tempdir().unwrap();
        let files = Arc::new(Files::in_directory(directory.path()).0);
        let context = Context::default();
        let (seat, others) = seat(Arc::clone(&files), problems);
        let start = Start {
            repository,
            ..Start::default()
        };
        let app = AppWindow::new(&context, start, seat, &Environment::default()).unwrap();
        Self {
            _directory: directory,
            files,
            context,
            window: Window::new(WindowState::default()),
            app,
            others,
            requests: Vec::new(),
            links: Vec::new(),
            texts: Vec::new(),
        }
    }

    fn resize(&mut self, state: WindowState) {
        self.window = Window::new(state);
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, self.window.size())),
            events,
            ..RawInput::default()
        };
        let Self { app, window, .. } = self;
        let mut output = self.context.run_ui(input, |ui| app.frame(ui, window));
        let shapes = output.shapes.iter();
        self.texts = shapes.flat_map(|shape| texts(&shape.shape)).collect();
        output.textures_delta.clear();
        self.keep(output.platform_output);
    }

    fn keep(&mut self, output: PlatformOutput) {
        self.requests.extend(self.window.take_requests());
        let links = output
            .commands
            .into_iter()
            .filter_map(|command| match command {
                OutputCommand::OpenUrl(link) => Some(link.url),
                _ => None,
            });
        self.links.extend(links);
    }

    /// Have the app ask for something in a frame.
    fn command(&mut self, command: WindowCommand) {
        let Self { app, window, .. } = self;
        let mut output = self.context.run_ui(RawInput::default(), |ui| {
            app.obey(command.clone(), ui, window);
        });
        output.textures_delta.clear();
        self.keep(output.platform_output);
    }

    fn wait_until(&mut self, what: &str, is_true: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !is_true(self) {
            assert!(
                start.elapsed() < PATIENCE,
                "waited in vain for {what}: {:?}",
                self.texts,
            );
            thread::sleep(Duration::from_millis(5));
            self.frame(Vec::new());
        }
    }

    fn wait_for(&mut self, text: &str) {
        self.wait_until(text, |desk| {
            desk.texts.iter().any(|shown| shown.contains(text))
        });
    }
}

#[test]
fn a_repository_gives_the_window_its_title_and_its_place_among_the_others() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "", "Begin");
    let mut desk = Desk::open(Some(fixture.path().to_owned()), &[]);
    desk.wait_for("Begin");
    let name = fixture.path().file_name().unwrap().to_str().unwrap();
    let title = desk.requests.iter().find_map(|request| match request {
        WindowRequest::SetTitle(title) => Some(title.as_str()),
        _ => None,
    });
    assert!(title.is_some_and(|title| title.contains(name)), "{title:?}");
    assert_eq!(desk.others.told().shown, [Some(fixture.path().to_owned())]);
}

#[test]
fn what_the_app_asks_for_reaches_the_window() {
    let mut desk = Desk::open(None, &[]);
    for (command, request) in [
        (
            WindowCommand::SetTitle("a".into()),
            WindowRequest::SetTitle("a".into()),
        ),
        (WindowCommand::Minimize, WindowRequest::Minimize),
        (WindowCommand::ToggleMaximize, WindowRequest::ToggleMaximize),
        (WindowCommand::Close, WindowRequest::Close),
        (WindowCommand::BeginMove, WindowRequest::BeginMove),
        (
            WindowCommand::ShowMenu,
            WindowRequest::ShowWindowMenu(egui::Pos2::ZERO),
        ),
        (
            WindowCommand::SetPrimarySelection("b".into()),
            WindowRequest::SetPrimarySelection("b".into()),
        ),
    ] {
        desk.command(command);
        assert_eq!(desk.requests, [request]);
        desk.requests.clear();
    }
}

#[test]
fn the_other_windows_are_opened_and_closed_by_the_program() {
    let mut desk = Desk::open(None, &[]);
    desk.command(WindowCommand::Open(Some("/a".into())));
    desk.command(WindowCommand::Open(None));
    let told = desk.others.told();
    assert_eq!(told.wanted, [Some("/a".into()), None]);
    assert!(!told.quits);
    let control = Modifiers::COMMAND;
    let key = Event::Key {
        key: Key::Q,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: control,
    };
    desk.frame(vec![Event::ModifiersChanged(control), key]);
    assert!(desk.others.told().quits);
    assert!(!desk.requests.contains(&WindowRequest::Close));
    desk.others.quit();
    desk.frame(Vec::new());
    assert!(desk.requests.contains(&WindowRequest::Close));
}

#[test]
fn what_cannot_be_opened_is_reported() {
    let mut desk = Desk::open(None, &[]);
    desk.command(WindowCommand::OpenFile("/gitgrs/is/not/there".into()));
    desk.wait_for("It could not be opened");
    desk.app.link_failed("https://a.b", "nobody is there");
    desk.wait_for("https://a.b could not be opened");
    desk.wait_for("Nobody is there");
    desk.app.frame_panicked("an index was out of range");
    desk.wait_for("Something in gitgrs went wrong");
    desk.wait_for("An index was out of range");
}

#[test]
fn a_link_is_opened_by_egui() {
    let mut desk = Desk::open(None, &[]);
    desk.command(WindowCommand::OpenUri("https://a.b".into()));
    assert_eq!(desk.links, ["https://a.b"]);
}

#[test]
fn a_font_that_is_not_installed_is_reported() {
    let mut desk = Desk::open(None, &[]);
    desk.files.preferences.update(|preferences| {
        preferences.interface.monospace_font = Some("gitgrs has no such font".to_owned());
    });
    desk.wait_for("The font cannot be used");
}

#[test]
fn settings_that_could_not_be_read_are_reported_at_first() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "", "Begin");
    let mut desk = Desk::open(Some(fixture.path().to_owned()), &["one.toml", "two.toml"]);
    desk.wait_for("Begin");
    desk.wait_for("Some settings could not be read");
    desk.wait_for("One.toml\ntwo.toml");
}

/// A window that is maximised has the size of the screen, which is not the one to go back to.
#[test]
fn the_size_of_the_window_is_kept_for_the_next_one() {
    let mut desk = Desk::open(None, &[]);
    let files = Arc::clone(&desk.files);
    let state = |size: Vec2, is_maximized| WindowState {
        size,
        is_maximized,
        ..WindowState::default()
    };
    desk.resize(state(vec2(700.0, 500.0), false));
    desk.frame(Vec::new());
    desk.resize(state(vec2(1920.0, 1080.0), true));
    desk.frame(Vec::new());
    drop(desk);
    let kept = files.window.get();
    assert_eq!((kept.width, kept.height), (700.0, 500.0));
    assert!(kept.is_maximized);
}

#[test]
fn the_theme_follows_the_desktop() {
    let mut desk = Desk::open(None, &[]);
    for (theme, is_dark) in [
        (ThemePreference::Light, false),
        (ThemePreference::Dark, true),
        (ThemePreference::Light, false),
        (ThemePreference::Unknown, true),
    ] {
        desk.resize(WindowState {
            theme,
            reduces_motion: is_dark,
            ..WindowState::default()
        });
        desk.frame(Vec::new());
        let style = desk.context.global_style();
        assert_eq!(style.visuals.dark_mode, is_dark, "{theme:?}");
        assert_eq!(style.animation_time == 0.0, is_dark, "{theme:?}");
    }
}

#[test]
fn the_icon_is_drawn_in_every_usual_size() {
    let icons = icons();
    let sizes: Vec<_> = icons.iter().map(ColorImage::resolution).collect();
    assert_eq!(sizes, [256, 128, 64, 32, 16].map(|side| [side, side]));
    for icon in icons {
        let is_empty = icon.pixels().iter().all(|pixel| pixel.a() == 0);
        assert!(!is_empty);
        assert_eq!(icon.pixels()[0].a(), 0, "the corners are round");
    }
}
