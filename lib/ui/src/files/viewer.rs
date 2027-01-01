use crate::{
    env::{Effect, Env, WindowCommand},
    scroll::Scroll,
    syntax::{Syntax, preferred_scheme},
    text::{Area, CodeStyle, Grid, TextArea, plain_area},
    theme::TEXT_SIZE,
    widget::inside,
};
use egui::{Align2, Event, FontId, Id, Rect, Ui};
use gitgrs_diff::{Line, Text};
use gitgrs_git::{FileVersion, GitError, Repository, looks_binary};
use gitgrs_worker::{JobFailure, Task};

/// The content of a file.
#[derive(Default)]
pub(super) struct Viewer {
    version: Option<FileVersion>,
    job: Option<Task<Content, GitError>>,
    content: Content,
    scroll: Scroll,
}

#[derive(Default)]
enum Content {
    #[default]
    Nothing,
    Text(Box<Code>),
    /// Why there is nothing to see.
    Notice(String),
}

struct Code {
    text: Text,
    area: TextArea,
    syntax: Syntax,
}

fn read(repository: &Repository, version: &FileVersion) -> Result<Content, GitError> {
    let bytes = repository.raw_content(version)?;
    if bytes.is_empty() {
        return Ok(Content::Notice("Empty file".to_owned()));
    }
    if looks_binary(&bytes) {
        return Ok(Content::Notice(format!(
            "Binary file, {} bytes",
            bytes.len(),
        )));
    }
    Ok(match Text::try_from(bytes) {
        Ok(text) => Content::Text(Box::new(Code {
            area: plain_area(text.clone()).1,
            text,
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

    pub(super) fn show(&mut self, ui: &mut Ui, rect: Rect, env: &mut Env<'_>) {
        ui.painter()
            .rect_filled(rect, 0.0, env.theme.surface.content);
        if let Some(result) = self.job.as_mut().and_then(Task::poll) {
            self.job = None;
            self.content = match result {
                Ok(content) => content,
                Err(JobFailure::Failed(error)) => Content::Notice(error.to_string()),
                Err(failure) => Content::Notice(failure.to_string()),
            };
        }
        let Some(version) = &self.version else {
            return;
        };
        match &mut self.content {
            Content::Nothing => {}
            Content::Notice(text) => {
                let font = FontId::proportional(TEXT_SIZE);
                let colour = env.theme.ink.dim;
                let painter = ui.painter_at(rect);
                painter.text(rect.center(), Align2::CENTER_CENTER, text, font, colour);
            }
            Content::Text(code) => {
                let scheme = preferred_scheme(env);
                code.syntax.update(env, scheme, &version.path, &code.text);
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
        let view = scroll.view(ui, rect, height);
        let ui = &inside(ui, rect);
        let id = Id::unique("file content");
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
        scroll.follow(ui, &response, &view);
        scroll.bar(ui, id, &view, height, env.theme);
        let is_copy = |event: &Event| matches!(event, Event::Copy);
        let is_copy = ui.input(|input| input.events.iter().any(is_copy));
        if is_copy
            && response.has_focus()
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
