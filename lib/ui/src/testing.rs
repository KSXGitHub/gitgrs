//! A window without a window system, for tests.

pub(crate) mod lines;
pub(crate) mod pictures;

pub(crate) use pictures::rgb;

use crate::{
    App, Start, WindowCommand, WindowInfo, app::job_threads, avatar, credentials::Questions,
    env::Env, user::User,
};
use clock::Clock;
use egui::{
    Color32, Context, CursorIcon, Event, Key, Modifiers, MouseWheelUnit, OutputCommand,
    PointerButton, Pos2, RawInput, Rect, Shape, TouchPhase, Vec2, ViewportInfo, WidgetInfo,
    epaint::ClippedShape, pos2, vec2,
};
use gitgrs_avatar::Avatars;
use gitgrs_fixture::Fixture;
use gitgrs_raster::{Frame, PixelSize, Rasterizer};
use gitgrs_settings::{Activity, Files};
use gitgrs_spelling::Places;
use gitgrs_trash::Trash;
use gitgrs_worker::Task;
use lines::{Line, lines};
use std::{
    cell::Cell,
    env, fs, mem,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

mod clock;

const WIDTH: u16 = 1366;
const HEIGHT: u16 = 960;
const PATIENCE: Duration = Duration::from_secs(20);

/// A text on the screen.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub(crate) text: String,
    pub(crate) rect: Rect,
}

/// Jobs that keep every thread busy.
#[must_use]
pub(crate) struct HeldJobs {
    jobs: Vec<(Sender<()>, Task<(), RecvError>)>,
    _hold: Arc<()>,
}

/// An [`App`] on a screen of its own, and the user in front of it.
pub(crate) struct Stage {
    pub(crate) context: Context,
    pub(crate) app: App,
    pub(crate) files: Arc<Files>,
    /// Where the files are. It goes away with the stage.
    pub(crate) home: Fixture,
    pub(crate) screen: Screen,
    input: Input,
    shown: Vec<Shown>,
    /// Something else has it as well while the jobs are held.
    hold: Arc<()>,
    /// What the app has asked of the window system.
    pub(crate) commands: Vec<WindowCommand>,
    /// What is in the clipboard.
    pub(crate) copied: Option<String>,
}

/// What the next frame is given.
struct Input {
    clock: Clock,
    events: Vec<Event>,
}

/// What the window is on.
pub(crate) struct Screen {
    rasterizer: Rasterizer,
    pub(crate) window: WindowInfo,
    /// How much of it the window covers.
    pub(crate) size: Vec2,
    lines: Vec<Line>,
    /// What the pointer on it looks like.
    pub(crate) cursor: CursorIcon,
    /// What a screen reader was last told about.
    pub(crate) told: Option<WidgetInfo>,
}

impl Stage {
    pub(crate) fn open(fixture: &Fixture) -> Self {
        Self::start(Start {
            repository: Some(fixture.path().to_owned()),
            ..Start::default()
        })
    }

    /// Open the repository of a fixture to commit something.
    pub(crate) fn open_to_commit(fixture: &Fixture) -> Self {
        Self::start(Start {
            repository: Some(fixture.path().to_owned()),
            activity: Some(Activity::Commit),
            ..Start::default()
        })
    }

    pub(crate) fn start(start: Start) -> Self {
        let home = Fixture::empty_directory();
        let (files, errors) = Files::in_directory(home.path());
        assert!(errors.is_empty(), "{errors:?}");
        Self::with_files(home, files, start)
    }

    /// List the projects of a user who has a home directory with nothing in it.
    pub(crate) fn with_home() -> Self {
        let stage = Self::start(Start::default());
        fs::create_dir(stage.user_home()).expect("make a home directory");
        stage
    }

    /// The home directory of the user, which [`Self::with_home`] makes.
    pub(crate) fn user_home(&self) -> PathBuf {
        self.home.join("home")
    }

    pub(crate) fn add_dictionary(&self, language: &str, words: &str) {
        let rules = "SET UTF-8\nTRY esianrtolcdugmphbyfvkw\nSFX S Y 1\nSFX S 0 s .\n";
        self.home
            .write(format!("dictionaries/{language}.aff"), rules);
        self.home
            .write(format!("dictionaries/{language}.dic"), words);
    }

    /// Put a repository in the list, as if it had been opened at that time.
    pub(crate) fn add_project(&self, path: &Path, opened: i64) {
        let path = path.to_owned();
        let projects = &self.files.projects;
        projects.update(move |projects| projects.touch(&path, opened));
    }

    /// Click the button of the header bar that lets projects be checked.
    pub(crate) fn click_select_button(&mut self) {
        // At the left of the menu and of the three buttons of the window.
        self.click_header_button(4);
    }

    /// Click the button of the header bar that shows and hides the search of the projects.
    pub(crate) fn click_search_button(&mut self) {
        self.click_header_button(5);
    }

    /// Click a button of the header bar, counted from the right.
    fn click_header_button(&mut self, index: u8) {
        let distance = 10.0 + (f32::from(index) + 0.5) * 42.0;
        self.click_at(pos2(f32::from(WIDTH) - distance, 28.0));
    }

    pub(crate) fn with_files(home: Fixture, files: Files, start: Start) -> Self {
        let context = Context::default();
        let files = Arc::new(files);
        let mut app = App::new(&context, Arc::clone(&files), start).expect("start the threads");
        // No server is there.
        let avatars = Avatars::new("http://127.0.0.1:1".to_owned(), home.join("avatars"));
        avatar::find_in(&context, avatars);
        app.act_for(User {
            home: home.join("home"),
            config_file: Some(home.join("home/.gitconfig")),
            trash: Some(Trash::new(home.join("trash"))),
            dictionaries: Places::new(vec![home.join("dictionaries")], None),
        });
        let size = PixelSize {
            width: WIDTH,
            height: HEIGHT,
        };
        Self {
            context,
            app,
            files,
            home,
            screen: Screen {
                rasterizer: Rasterizer::new(size),
                window: WindowInfo {
                    is_focused: true,
                    prefers_dark: Some(true),
                    ..WindowInfo::default()
                },
                size: vec2(WIDTH.into(), HEIGHT.into()),
                lines: Vec::new(),
                cursor: CursorIcon::default(),
                told: None,
            },
            input: Input {
                clock: Clock::start(),
                events: Vec::new(),
            },
            shown: Vec::new(),
            hold: Arc::default(),
            commands: Vec::new(),
            copied: None,
        }
    }

    /// Let no time pass from one frame to the next, until [`Self::go_on`].
    pub(crate) fn stand_still(&mut self) {
        self.input.clock.stop();
    }

    pub(crate) fn go_on(&mut self) {
        self.input.clock.go_on();
    }

    pub(crate) fn listen_to(&mut self, questions: Questions) {
        self.app.listen_to(questions);
    }

    /// The colour of a pixel, without its alpha.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "it is on screen"
    )]
    pub(crate) fn colour_at(&self, position: Pos2) -> [u8; 3] {
        let canvas = self.screen.rasterizer.canvas();
        let pixel = canvas.pixel(position.x as u16, position.y as u16);
        let [red, green, blue, _] = pixel.expect("it is on screen").to_srgba_unmultiplied();
        [red, green, blue]
    }

    /// The colours of the pixels from one place to another at the same height.
    pub(crate) fn colours_between(&self, from: Pos2, to: Pos2) -> Vec<[u8; 3]> {
        let places = (0..WIDTH).map(|step| from + vec2(step.into(), 0.0));
        let places = places.take_while(|place| place.x < to.x);
        places.map(|place| self.colour_at(place)).collect()
    }

    /// How many textures there are, one of which is for the letters.
    pub(crate) fn texture_count(&self) -> usize {
        self.context.tex_manager().read().num_allocated()
    }

    /// Keep what is on the screen as a picture, once nothing fades in any more.
    pub(crate) fn settled_picture(&mut self, name: &str) {
        if env::var_os("GITGRS_PICTURES").is_some() {
            self.settle();
            self.picture(name);
        }
    }

    /// Let a second pass in small steps, in which every movement comes to its end.
    fn settle(&mut self) {
        for _ in 0..20 {
            self.input.clock.skip(0.05);
            self.frame();
        }
    }

    /// Turn the wheel in the middle of the window.
    pub(crate) fn scroll(&mut self, points: f32) {
        let middle = pos2(f32::from(WIDTH) / 2.0, f32::from(HEIGHT) / 2.0);
        self.scroll_at(middle, points);
    }

    pub(crate) fn scroll_at(&mut self, place: Pos2, points: f32) {
        self.send(Event::PointerMoved(place));
        self.send(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, points),
            phase: TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        self.settle();
    }

    /// The colour at a place, in the order that the rasterizer has.
    pub(crate) fn pixel(&self, [left, top]: [usize; 2]) -> [u8; 4] {
        let (pixels, _) = self.screen.rasterizer.canvas().bytes().as_chunks();
        pixels[top * usize::from(WIDTH) + left]
    }

    pub(crate) fn pixels(&self) -> Vec<u8> {
        self.screen.rasterizer.canvas().bytes().to_vec()
    }

    pub(crate) fn is_watching(&self) -> bool {
        self.app.is_watching()
    }

    /// Do something that a view would do in a frame.
    pub(crate) fn act(&mut self, act: impl FnOnce(&mut Env<'_>)) {
        self.app.act(act);
    }

    /// Close the window, and return what it has kept.
    pub(crate) fn close(self) -> Arc<Files> {
        self.files
    }

    /// Let no job begin that is asked for from now on, until the result is dropped.
    pub(crate) fn hold_jobs(&mut self) -> HeldJobs {
        self.hold_jobs_and(|| {})
    }

    /// Hold the jobs, and do something on each thread once it has nothing else to do.
    fn hold_jobs_and(&mut self, begin: impl Fn() + Clone + Send + 'static) -> HeldJobs {
        let mut held = HeldJobs {
            jobs: Vec::new(),
            _hold: Arc::clone(&self.hold),
        };
        self.act(|env| {
            for _ in 0..job_threads().get() {
                let (hold, released) = mpsc::channel();
                let begin = begin.clone();
                let job = env.spawner.spawn(move |_, _| {
                    begin();
                    released.recv()
                });
                held.jobs.push((hold, job));
            }
        });
        held
    }

    /// Wait for every job that changes files to be over, and for the window to know of it.
    pub(crate) fn finish_writing(&mut self) {
        self.act(|env| env.spawner.wait_for_writers());
        // Only now does the window ask for the job that reads the repository again.
        self.frame();
        self.finish_jobs();
    }

    /// Wait for every job that computes to be over, and draw what it found.
    pub(crate) fn finish_jobs(&mut self) {
        let (begin, begun) = mpsc::channel();
        let threads = job_threads().get();
        let held = self.hold_jobs_and(move || begin.send(()).expect("somebody waits for it"));
        // Once all threads are at one of these, none is at another job.
        for _ in 0..threads {
            begun.recv().expect("the job begins");
        }
        drop(held);
        self.frame();
    }

    /// Draw frames until nothing asks for another one soon. Without a user, a window that is
    /// drawn again and again only wastes power.
    pub(crate) fn wait_for_rest(&mut self) {
        self.finish_jobs();
        let asked = Arc::new(AtomicBool::new(false));
        let ask = Arc::clone(&asked);
        self.context.set_request_repaint_callback(move |info| {
            if info.delay < Duration::from_millis(100) {
                ask.store(true, Ordering::Relaxed);
            }
        });
        let quiet = Cell::new(0);
        self.wait_until("rest", |_| {
            let was_asked = asked.swap(false, Ordering::Relaxed);
            quiet.set(if was_asked { 0 } else { quiet.get() + 1 });
            quiet.get() == 10
        });
    }

    pub(crate) fn frame(&mut self) {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen.size)),
            time: Some(self.input.clock.seconds()),
            events: mem::take(&mut self.input.events),
            focused: true,
            ..RawInput::default()
        };
        let viewport = ViewportInfo {
            native_pixels_per_point: Some(1.0),
            ..ViewportInfo::default()
        };
        input.viewports.insert(input.viewport_id, viewport);
        let info = self.screen.window;
        let mut commands = Vec::new();
        let output = self.context.run_ui(input, |ui| {
            commands.extend(self.app.frame(ui, info));
        });
        self.commands.extend(commands);
        self.screen.cursor = output.platform_output.cursor_icon;
        if let Some(event) = output.platform_output.events.last() {
            self.screen.told = Some(event.widget_info().clone());
        }
        for command in output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.copied = Some(text);
            }
        }
        self.shown = output.shapes.iter().flat_map(texts).collect();
        self.screen.lines = output.shapes.iter().filter_map(lines).collect();
        let primitives = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        self.screen.rasterizer.paint(Frame {
            textures: output.textures_delta,
            primitives: &primitives,
            pixels_per_point: output.pixels_per_point,
            background: egui::Color32::BLACK,
        });
    }

    /// Draw frames until something is true.
    pub(crate) fn wait_until(&mut self, what: &str, is_true: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        loop {
            self.frame();
            if is_true(self) {
                return;
            }
            if start.elapsed() > PATIENCE {
                self.picture("timeout");
                panic!(
                    "waited in vain for {what}; the screen shows {:#?}",
                    self.texts(),
                );
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub(crate) fn wait_for(&mut self, text: &str) {
        self.wait_until(text, |stage| stage.shows(text));
    }

    pub(crate) fn texts(&self) -> Vec<&str> {
        self.shown.iter().map(|shown| shown.text.as_str()).collect()
    }

    /// The last file that another program was asked to open.
    pub(crate) fn opened_file(&self) -> Option<&Path> {
        let mut commands = self.commands.iter().rev();
        commands.find_map(|command| match command {
            WindowCommand::OpenFile(path) => Some(path.as_path()),
            _ => None,
        })
    }

    /// Whether a text is on the screen, as a whole or as a part of another.
    pub(crate) fn shows(&self, text: &str) -> bool {
        self.shown.iter().any(|shown| shown.text.contains(text))
    }

    /// A text with this end that had no room for its middle.
    pub(crate) fn find_cut(&self, end: &str) -> Option<String> {
        let ends = self.shown.iter().filter(|shown| shown.text.ends_with(end));
        let mut texts = ends.map(|shown| &shown.text);
        texts.find(|text| text.contains('…')).cloned()
    }

    /// Where a text is, as a whole if possible.
    pub(crate) fn find(&self, text: &str) -> Rect {
        let whole = self.shown.iter().find(|shown| shown.text == text);
        let found = whole.or_else(|| self.shown.iter().find(|shown| shown.text.contains(text)));
        let found = found.unwrap_or_else(|| panic!("no {text:?} among {:#?}", self.texts()));
        found.rect
    }

    /// Where there are lines of a colour.
    pub(crate) fn lines_in(&self, colour: Color32) -> Vec<Rect> {
        let lines = self
            .screen
            .lines
            .iter()
            .filter(|line| line.colour == colour);
        lines.map(|line| line.rect).collect()
    }

    /// Where each copy of a text is.
    pub(crate) fn find_all(&self, text: &str) -> Vec<Rect> {
        let found = self.shown.iter().filter(|shown| shown.text == text);
        found.map(|shown| shown.rect).collect()
    }

    /// Let something happen that no other method is for.
    pub(crate) fn send(&mut self, event: Event) {
        self.input.events.push(event);
        self.frame();
    }

    pub(crate) fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.send(Event::PointerMoved(from));
        self.send(button(from, true));
        self.send(Event::PointerMoved(from.lerp(to, 0.5)));
        self.send(Event::PointerMoved(to));
        self.send(button(to, false));
        self.frame();
    }

    fn press(&mut self, position: Pos2, button: PointerButton) {
        self.input.events.push(Event::PointerMoved(position));
        self.frame();
        for pressed in [true, false] {
            self.input.events.push(Event::PointerButton {
                pos: position,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.frame();
    }

    /// Press and release the button within one frame, as a touchpad does.
    pub(crate) fn tap_at(&mut self, pos: Pos2) {
        self.send(Event::PointerMoved(pos));
        let button = |pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.input.events.extend([true, false].map(button));
        self.frame();
    }

    pub(crate) fn click_at(&mut self, position: Pos2) {
        self.press(position, PointerButton::Primary);
    }

    /// Point at a text, which moves as long as what is above it is still being loaded.
    fn point_at(&mut self, text: &str) -> Pos2 {
        let mut position = self.find(text).center();
        for _ in 0..100 {
            self.send(Event::PointerMoved(position));
            if Arc::strong_count(&self.hold) == 1 {
                // What a job finds can move the text.
                self.finish_jobs();
            }
            let pointed = mem::replace(&mut position, self.find(text).center());
            if pointed == position {
                return position;
            }
        }
        panic!("{text:?} does not stop moving");
    }

    pub(crate) fn click(&mut self, text: &str) {
        let position = self.point_at(text);
        self.click_at(position);
    }

    /// Click on a text that was drawn on top of others like it.
    pub(crate) fn click_last(&mut self, text: &str) {
        let mut shown = self.shown.iter().rev();
        let found = shown.find(|shown| shown.text == text);
        let found = found.unwrap_or_else(|| panic!("no {text:?} among {:#?}", self.texts()));
        self.click_at(found.rect.center());
    }

    /// Click on the field that a label is in front of.
    pub(crate) fn click_right_of(&mut self, label: &str) {
        let rect = self.find(label);
        self.click_at(pos2(rect.right() + 90.0, rect.center().y));
    }

    /// Move the pointer to a text, and leave it there.
    pub(crate) fn hover(&mut self, text: &str) {
        // egui shows no tooltip if the pointer moves right after a click.
        self.input.clock.skip(1.0);
        self.point_at(text);
    }

    pub(crate) fn secondary_click(&mut self, text: &str) {
        let position = self.point_at(text);
        self.secondary_click_at(position);
    }

    pub(crate) fn secondary_click_at(&mut self, position: Pos2) {
        self.press(position, PointerButton::Secondary);
    }

    pub(crate) fn double_click(&mut self, text: &str) {
        let position = self.point_at(text);
        // However long a frame takes on a busy computer, the two clicks belong together.
        self.input.clock.stop();
        self.click_at(position);
        self.click_at(position);
        self.input.clock.go_on();
    }

    pub(crate) fn key(&mut self, modifiers: Modifiers, key: Key) {
        for pressed in [true, false] {
            self.input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        self.input
            .events
            .push(Event::ModifiersChanged(Modifiers::NONE));
        self.frame();
        self.frame();
    }

    pub(crate) fn write(&mut self, text: &str) {
        self.input.events.push(Event::Text(text.to_owned()));
        self.frame();
        self.frame();
    }

    /// Keep what is on the screen as a picture, where `GITGRS_PICTURES` says.
    pub(crate) fn picture(&self, name: &str) {
        let directory = env::var_os("GITGRS_PICTURES").filter(|directory| !directory.is_empty());
        let Some(directory) = directory.map(PathBuf::from) else {
            return;
        };
        let canvas = self.screen.rasterizer.canvas();
        let mut picture = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        for pixel in canvas.to_rgba().as_chunks::<4>().0 {
            picture.extend(pixel.iter().take(3));
        }
        let file = directory.join(name).with_extension("ppm");
        fs::write(file, picture).expect("write the picture");
    }
}

fn texts(shape: &ClippedShape) -> Vec<Shown> {
    fn collect(shape: &Shape, clip: Rect, texts: &mut Vec<Shown>) {
        match shape {
            Shape::Text(text) => {
                let rect = text.visual_bounding_rect().intersect(clip);
                if rect.is_positive() {
                    texts.push(Shown {
                        text: text.galley.text().to_owned(),
                        rect,
                    });
                }
            }
            Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, clip, texts);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    collect(&shape.shape, shape.clip_rect, &mut found);
    found
}
