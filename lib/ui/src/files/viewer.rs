use super::exhibit::Exhibit;
use crate::{
    env::{Effect, Env, WindowCommand},
    keyboard::outline_area,
    picture::format_of_file,
    scroll::{Scroll, focus_on_touch},
    syntax::{self, Syntax, preferred_scheme},
    text::{Area, CodeStyle, Grid, TextArea, copy_menu, plain_area},
    widget::{describe_choice, inside, paint_remark},
};
use egui::{Button, Event, Id, Rect, Ui, vec2};
use gitgrs_diff::{Line, Text};
use gitgrs_git::{FileVersion, GitError, Repository, TextEncoding, looks_binary};
use gitgrs_worker::{JobFailure, Task};
use std::sync::LazyLock;

/// The text of a file, which scrolls with the keys while it has the focus.
static CONTENT: LazyLock<Id> = LazyLock::new(|| Id::unique("file content"));

/// The content of a file.
#[derive(Default)]
pub(super) struct Viewer {
    version: Option<FileVersion>,
    job: Option<Task<Content, GitError>>,
    content: Content,
    scroll: Scroll,
    /// Whether the user prefers the picture to the text that describes it.
    shows_drawing: bool,
}

#[derive(Default)]
enum Content {
    #[default]
    Nothing,
    Text(Box<Code>),
    Picture(Exhibit),
    /// Why there is nothing to see.
    Notice(String),
}

struct Code {
    text: Text,
    encoding: TextEncoding,
    area: TextArea,
    syntax: Syntax,
    /// The picture that the text describes, if it describes one.
    drawing: Option<Exhibit>,
}

/// The height of the bar above a drawing.
const SWITCH_HEIGHT: f32 = 44.0;

/// Draw the two ways to look at a drawing. Returns whether the other one was chosen.
fn show_switch(ui: &mut Ui, bar: Rect, shows_drawing: &mut bool) -> bool {
    let before = *shows_drawing;
    let size = vec2(90.0, 28.0);
    for (is_drawing, name, side) in [(false, "Text", -0.5), (true, "Image", 0.5)] {
        let middle = bar.center() + vec2(side * (size.x + 8.0), 0.0);
        let is_on = before == is_drawing;
        let button = Button::selectable(is_on, name);
        let response = ui.put(Rect::from_center_size(middle, size), button);
        describe_choice(&response, name, is_on);
        if response.clicked() {
            *shows_drawing = is_drawing;
        }
    }
    *shows_drawing != before
}

fn read(repository: &Repository, version: &FileVersion) -> Result<Content, GitError> {
    let bytes = repository.raw_content(version)?;
    if bytes.is_empty() {
        return Ok(Content::Notice("Empty file".to_owned()));
    }
    let format = format_of_file(version);
    if looks_binary(&bytes) {
        if let Some(format) = format {
            return Ok(Content::Picture(Exhibit::of_bytes(&bytes, format)));
        }
        return Ok(Content::Notice(format!(
            "Binary file, {} bytes",
            bytes.len(),
        )));
    }
    let encoding = repository.text_encoding(&version.path, &bytes)?;
    Ok(match Text::try_from(bytes) {
        Ok(text) => Content::Text(Box::new(Code {
            area: plain_area(text.clone(), encoding).1,
            drawing: format.map(|format| Exhibit::Unread(text.clone(), format)),
            text,
            encoding,
            syntax: Syntax::default(),
        })),
        Err(error) => Content::Notice(error.to_string()),
    })
}

impl Viewer {
    /// Show another file, as soon as it has been read.
    pub(super) fn load(
        &mut self,
        version: Option<&FileVersion>,
        repository: &Repository,
        env: &Env<'_>,
    ) {
        if self.version.as_ref() == version {
            return;
        }
        let path = |version: Option<&FileVersion>| version.map(|version| version.path.clone());
        if path(self.version.as_ref()) != path(version) {
            self.scroll = Scroll::default();
            self.content = Content::Nothing;
        }
        self.version = version.cloned();
        self.job = version.map(|version| {
            let (repository, version) = (repository.clone(), version.clone());
            env.spawner.spawn(move |_, _| read(&repository, &version))
        });
    }

    /// Whether there is no file to show.
    pub(super) fn is_empty(&self) -> bool {
        self.version.is_none()
    }

    fn poll(&mut self) {
        if let Some(result) = self.job.as_mut().and_then(Task::poll) {
            self.job = None;
            self.content = match result {
                Ok(content) => content,
                Err(JobFailure::Failed(error)) => Content::Notice(error.to_string()),
                Err(failure) => Content::Notice(failure.to_string()),
            };
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        ui.painter()
            .rect_filled(rect, 0.0, env.theme.surface.content);
        self.poll();
        let Some(version) = &self.version else {
            return;
        };
        match &mut self.content {
            Content::Nothing => {}
            Content::Notice(text) => {
                paint_remark(ui, rect, &*text, env.theme);
            }
            Content::Picture(exhibit) => exhibit.show(ui, rect, &mut self.scroll, env),
            Content::Text(code) => {
                let mut rect = rect;
                if code.drawing.is_some() {
                    let (bar, rest) = rect.split_top_bottom_at_y(rect.top() + SWITCH_HEIGHT);
                    if show_switch(ui, bar, &mut self.shows_drawing) {
                        self.scroll = Scroll::default();
                    }
                    rect = rest;
                }
                if let Some(drawing) = code.drawing.as_mut().filter(|_| self.shows_drawing) {
                    return drawing.show(ui, rect, &mut self.scroll, env);
                }
                let scheme = preferred_scheme(env);
                let source = syntax::Code {
                    path: &version.path,
                    text: &code.text,
                    encoding: code.encoding,
                };
                code.syntax.update(env, scheme, source);
                code.show(ui, rect, &mut self.scroll, env);
            }
        }
    }
}

impl Code {
    fn show(&mut self, ui: &mut Ui, rect: Rect, scroll: &mut Scroll, env: &mut Env<'_>) {
        let options = env.preferences.diff.text;
        let grid = Grid::preferred(ui.painter(), env.preferences, options);
        let height = self.area.height(&grid);
        scroll.react_to_keys(ui, rect, *CONTENT);
        let view = scroll.view(ui, rect, height);
        let ui = &inside(ui, rect);
        let id = CONTENT.with("text");
        let area = Area {
            id,
            view: &view,
            top: 0,
            left: rect.left(),
            right: rect.right(),
            grid: &grid,
            wraps: options.wrap,
            selects_text: true,
        };
        let style = CodeStyle {
            syntax: &self.syntax,
            line_count: Line(self.text.line_count()).index(),
            theme: env.theme,
        };
        let response = self.area.show(ui, env, &area, &style).response;
        focus_on_touch(ui, &response, *CONTENT);
        copy_menu(&response, || self.area.selected_text(), env);
        scroll.follow(ui, &response, &view);
        scroll.bar(ui, id, &view, height, env.theme);
        outline_area(ui, rect, *CONTENT, env.theme);
        let is_copy = |event: &Event| matches!(event, Event::Copy);
        let is_copy = ui.input(|input| input.events.iter().any(is_copy));
        if is_copy
            && ui.memory(|memory| memory.has_focus(*CONTENT))
            && let Some(text) = self.area.selected_text()
        {
            env.emit(Effect::CopyText(text));
        }
        if response.drag_stopped()
            && let Some(text) = self.area.selected_text()
        {
            env.command(WindowCommand::SetPrimarySelection(text));
        }
    }
}
