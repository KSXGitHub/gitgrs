use super::{AppWindow, icons, options};
use crate::windows::{
    Problem,
    testing::{Others, seat},
};
use egui::{
    ColorImage, Context, Event, Key, Modifiers, OutputCommand, PlatformOutput, PointerButton,
    RawInput, Rect, Shape, Vec2, vec2,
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
    /// What is on the screen, and where.
    texts: Vec<(String, Rect)>,
    /// The time of the next frame, if that is not the time that has passed.
    time: Option<f64>,
}

/// The zoom, which changes with the next frame.
fn zoom_of(context: &Context) -> f32 {
    let mut output = context.run_ui(RawInput::default(), |_| {});
    output.textures_delta.clear();
    context.zoom_factor()
}

fn texts(shape: &Shape) -> Vec<(String, Rect)> {
    match shape {
        Shape::Text(text) => vec![(text.galley.text().to_owned(), text.visual_bounding_rect())],
        Shape::Vec(shapes) => shapes.iter().flat_map(texts).collect(),
        _ => Vec::new(),
    }
}

impl Desk {
    fn open(repository: Option<PathBuf>, problems: &[Problem]) -> Self {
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
            time: None,
        }
    }

    fn resize(&mut self, state: WindowState) {
        self.window = Window::new(state);
    }

    /// Returns how long the window may sleep after the frame.
    fn frame(&mut self, events: Vec<Event>) -> Duration {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, self.window.size())),
            events,
            time: self.time,
            ..RawInput::default()
        };
        let Self { app, window, .. } = self;
        let mut output = self.context.run_ui(input, |ui| app.frame(ui, window));
        let viewports = output.viewport_output.values();
        let sleep = viewports.map(|output| output.repaint_delay).min().unwrap();
        let shapes = output.shapes.iter();
        self.texts = shapes.flat_map(|shape| texts(&shape.shape)).collect();
        output.textures_delta.clear();
        self.keep(output.platform_output);
        sleep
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

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        let key = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.frame(vec![Event::ModifiersChanged(modifiers), key]);
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// Click the last text that reads like this.
    fn click(&mut self, text: &str) {
        let mut shown = self.texts.iter().rev();
        let (_, rect) = shown.find(|(shown, _)| shown == text).unwrap();
        let pos = rect.center();
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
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
            desk.texts.iter().any(|(shown, _)| shown.contains(text))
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
    assert_eq!(desk.others.told().shown, [], "they expect this one");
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
    desk.command(WindowCommand::Open(Start::on("/a".into())));
    desk.command(WindowCommand::Open(Start::default()));
    let told = desk.others.told();
    assert_eq!(told.wanted, [Some("/a".into()), None]);
    assert!(!told.quits);
    desk.press(Modifiers::COMMAND, Key::Q);
    assert!(desk.others.told().quits);
    assert!(!desk.requests.contains(&WindowRequest::Close));
    desk.others.quit();
    desk.frame(Vec::new());
    assert!(desk.requests.contains(&WindowRequest::Close));
}

#[test]
fn what_cannot_be_opened_is_reported() {
    let mut desk = Desk::open(None, &[]);
    let directory = tempdir().unwrap();
    desk.command(WindowCommand::OpenFile(directory.path().join("gone")));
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
fn a_window_that_fails_to_show_a_repository_gives_it_up() {
    let directory = tempdir().unwrap();
    let mut desk = Desk::open(Some(directory.path().join("gone")), &[]);
    desk.frame(Vec::new());
    desk.wait_for("could not be opened");
    assert_eq!(desk.others.told().shown, [None]);
}

#[test]
fn the_user_chooses_among_the_installed_fonts() {
    let mut desk = Desk::open(None, &[]);
    desk.files.preferences.update(|preferences| {
        preferences.interface.monospace_font = Some("gitgrs has no such font".to_owned());
    });
    desk.press(Modifiers::COMMAND, Key::Comma);
    desk.wait_for("Interface");
    desk.click("Interface");
    desk.wait_for("The font gitgrs has no such font is not installed.");
}

#[test]
fn what_went_wrong_at_the_start_is_reported() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "", "Begin");
    let problem = |title: &str| Problem {
        title: title.to_owned(),
        text: "one\ntwo".to_owned(),
    };
    let problems = ["First", "Second"].map(problem);
    let mut desk = Desk::open(Some(fixture.path().to_owned()), &problems);
    desk.wait_for("Begin");
    desk.wait_for("Second");
    desk.wait_for("One\ntwo");
    desk.press(Modifiers::NONE, Key::Escape);
    desk.wait_for("First");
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
    let next = options(&files);
    assert_eq!(next.size, vec2(700.0, 500.0));
    assert!(next.is_maximized);
}

/// A program that is killed has no last moment to write it in.
#[test]
fn the_size_is_written_once_it_has_stopped_changing() {
    let mut desk = Desk::open(None, &[]);
    let state = |width: f32| WindowState {
        size: vec2(width, 500.0),
        ..WindowState::default()
    };
    let mut kept_at = |time: f64, width: f32| {
        desk.time = Some(time);
        desk.resize(state(width));
        let sleep = desk.frame(Vec::new());
        (desk.files.window.get().width, sleep)
    };
    let before = kept_at(0.0, 700.0).0;
    for (time, width) in [(0.3, 710.0), (0.6, 720.0), (1.0, 720.0)] {
        let (kept, sleep) = kept_at(time, width);
        assert_eq!(kept, before, "at {time}");
        assert!(sleep <= Duration::from_millis(500), "at {time}: {sleep:?}");
    }
    assert_eq!(kept_at(1.2, 720.0).0, 720.0);
    desk.files.window.update(|window| window.width = 1.0);
    desk.time = Some(10.0);
    desk.frame(Vec::new());
    assert_eq!(desk.files.window.get().width, 1.0, "nothing has changed");
}

#[test]
fn a_window_has_icons_and_cannot_become_too_small_to_use() {
    let directory = tempdir().unwrap();
    let (files, _) = Files::in_directory(directory.path());
    let options = options(&files);
    assert!(!options.icons.is_empty());
    assert!(options.min_size.min_elem() >= 400.0);
    assert!(options.size.x >= options.min_size.x && options.size.y >= options.min_size.y);
}

#[test]
fn the_user_chooses_the_window_system() {
    let directory = tempdir().unwrap();
    let (files, _) = Files::in_directory(directory.path());
    assert!(!options(&files).environment.prefers_wayland);
    files
        .preferences
        .update(|preferences| preferences.general.prefer_wayland = true);
    assert!(options(&files).environment.prefers_wayland);
}

/// Without that, a desktop shows the window without the name and the icon of its launcher.
#[test]
fn the_launcher_names_the_window_that_it_opens() {
    let launcher = include_str!("../../../../assets/gitgrs.desktop");
    let directory = tempdir().unwrap();
    let (files, _) = Files::in_directory(directory.path());
    let class = format!("StartupWMClass={}", options(&files).app_id);
    assert!(launcher.lines().any(|line| line == class));
}

#[test]
fn the_zoom_is_kept_and_does_not_change_the_size() {
    let mut desk = Desk::open(None, &[]);
    let files = Arc::clone(&desk.files);
    desk.context.set_zoom_factor(2.0);
    desk.resize(WindowState {
        size: vec2(700.0, 500.0),
        ..WindowState::default()
    });
    desk.frame(Vec::new());
    drop(desk);
    let kept = *files.window.get();
    assert_eq!((kept.width, kept.height), (1400.0, 1000.0));
    assert_eq!(kept.zoom, 2.0);
    for (zoom, applied) in [(2.0, 2.0), (1000.0, 4.0), (0.0, 0.5)] {
        files.window.update(move |window| window.zoom = zoom);
        let context = Context::default();
        let (seat, _others) = seat(Arc::clone(&files), &[]);
        let environment = Environment::default();
        let _app = AppWindow::new(&context, Start::default(), seat, &environment).unwrap();
        assert_eq!(zoom_of(&context), applied);
    }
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

/// There is no desktop to ask in a test.
#[test]
fn a_file_that_cannot_be_shown_in_its_directory_is_reported() {
    let fixture = Fixture::new();
    fixture.write("file", "");
    for name in ["file", "gone"] {
        let mut desk = Desk::open(None, &[]);
        desk.command(WindowCommand::ShowFile(fixture.join(name)));
        desk.wait_for("It could not be opened");
    }
}
