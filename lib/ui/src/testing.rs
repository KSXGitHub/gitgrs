//! A window without a window system, for tests.

use crate::{App, Start, WindowCommand, WindowInfo, credentials::Questions, env::Env};
use egui::{
    Context, Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, RawInput, Rect, Shape,
    ViewportInfo, epaint::ClippedShape, pos2, vec2,
};
use gitgrs_fixture::Fixture;
use gitgrs_raster::{Frame, PixelSize, Rasterizer};
use gitgrs_settings::Files;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const WIDTH: u16 = 1366;
const HEIGHT: u16 = 960;
const PATIENCE: Duration = Duration::from_secs(20);

/// A text on the screen.
#[derive(Clone, Debug)]
pub(crate) struct Shown {
    pub(crate) text: String,
    pub(crate) rect: Rect,
}

/// An [`App`] on a screen of its own, and the user in front of it.
pub(crate) struct Stage {
    context: Context,
    app: App,
    pub(crate) files: Arc<Files>,
    /// Where the files are. It goes away with the stage.
    _home: Fixture,
    rasterizer: Rasterizer,
    started: Instant,
    events: Vec<Event>,
    shown: Vec<Shown>,
    /// What the app has asked of the window system.
    pub(crate) commands: Vec<WindowCommand>,
    /// What is in the clipboard.
    pub(crate) copied: Option<String>,
}

impl Stage {
    /// Open the repository of a fixture.
    pub(crate) fn open(fixture: &Fixture) -> Self {
        Self::start(Start {
            repository: Some(fixture.path().to_owned()),
            ..Start::default()
        })
    }

    pub(crate) fn start(start: Start) -> Self {
        let home = Fixture::empty_directory();
        let (files, errors) = Files::in_directory(home.path());
        assert!(errors.is_empty(), "{errors:?}");
        Self::with_files(home, files, start)
    }

    pub(crate) fn with_files(home: Fixture, files: Files, start: Start) -> Self {
        let context = Context::default();
        let files = Arc::new(files);
        let app = App::new(&context, Arc::clone(&files), start).expect("start the threads");
        let size = PixelSize {
            width: WIDTH,
            height: HEIGHT,
        };
        Self {
            context,
            app,
            files,
            _home: home,
            rasterizer: Rasterizer::new(size),
            started: Instant::now(),
            events: Vec::new(),
            shown: Vec::new(),
            commands: Vec::new(),
            copied: None,
        }
    }

    pub(crate) fn listen_to(&mut self, questions: Questions) {
        self.app.listen_to(questions);
    }

    pub(crate) fn is_watching(&self) -> bool {
        self.app.is_watching()
    }

    /// Do something that a view would do in a frame.
    pub(crate) fn act(&mut self, act: impl FnOnce(&mut Env<'_>)) {
        self.app.act(act);
    }

    /// Draw one frame.
    pub(crate) fn frame(&mut self) {
        let size = vec2(WIDTH.into(), HEIGHT.into());
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.started.elapsed().as_secs_f64()),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..RawInput::default()
        };
        let viewport = ViewportInfo {
            native_pixels_per_point: Some(1.0),
            ..ViewportInfo::default()
        };
        input.viewports.insert(input.viewport_id, viewport);
        let info = WindowInfo {
            is_focused: true,
            prefers_dark: Some(true),
            ..WindowInfo::default()
        };
        let mut commands = Vec::new();
        let output = self.context.run_ui(input, |ui| {
            commands.extend(self.app.frame(ui, info));
        });
        self.commands.extend(commands);
        for command in output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.copied = Some(text);
            }
        }
        self.shown = output.shapes.iter().flat_map(texts).collect();
        let primitives = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        self.rasterizer.paint(Frame {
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

    /// Where a text is, as a whole if possible.
    pub(crate) fn find(&self, text: &str) -> Rect {
        let whole = self.shown.iter().find(|shown| shown.text == text);
        let found = whole.or_else(|| self.shown.iter().find(|shown| shown.text.contains(text)));
        let found = found.unwrap_or_else(|| panic!("no {text:?} among {:#?}", self.texts()));
        found.rect
    }

    /// Where each copy of a text is.
    pub(crate) fn find_all(&self, text: &str) -> Vec<Rect> {
        let found = self.shown.iter().filter(|shown| shown.text == text);
        found.map(|shown| shown.rect).collect()
    }

    /// Let something happen that no other method is for.
    pub(crate) fn send(&mut self, event: Event) {
        self.events.push(event);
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
        self.events.push(Event::PointerMoved(position));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: position,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.frame();
    }

    pub(crate) fn click_at(&mut self, position: Pos2) {
        self.press(position, PointerButton::Primary);
    }

    pub(crate) fn click(&mut self, text: &str) {
        self.click_at(self.find(text).center());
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

    pub(crate) fn secondary_click(&mut self, text: &str) {
        self.press(self.find(text).center(), PointerButton::Secondary);
    }

    pub(crate) fn double_click(&mut self, text: &str) {
        let position = self.find(text).center();
        self.click_at(position);
        self.click_at(position);
    }

    pub(crate) fn key(&mut self, modifiers: Modifiers, key: Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        self.events.push(Event::ModifiersChanged(Modifiers::NONE));
        self.frame();
        self.frame();
    }

    pub(crate) fn write(&mut self, text: &str) {
        self.events.push(Event::Text(text.to_owned()));
        self.frame();
        self.frame();
    }

    /// Keep what is on the screen as a picture, where `GITGRS_PICTURES` says.
    pub(crate) fn picture(&self, name: &str) {
        let directory = env::var_os("GITGRS_PICTURES").filter(|directory| !directory.is_empty());
        let Some(directory) = directory.map(PathBuf::from) else {
            return;
        };
        let canvas = self.rasterizer.canvas();
        let mut picture = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        for pixel in canvas.to_rgba().as_chunks::<4>().0 {
            picture.extend(pixel.iter().take(3));
        }
        let file = directory.join(name).with_extension("ppm");
        fs::write(file, picture).expect("write the picture");
    }
}

/// The texts in a shape.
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
