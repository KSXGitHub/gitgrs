use super::{
    content::{Comparison, DiffOptions, Extent, TextDiff, read},
    rows::{Colours, DiffRows, DiffStyle, Side},
};
use crate::{
    env::Env,
    text::{Area, Grid, TextArea},
};
use egui::{Id, Response, Ui};
use gitgrs_diff::Version;
use gitgrs_git::{FileChange, GitError, Repository};
use gitgrs_highlight::Scheme;
use gitgrs_settings::TextDiffMode;
use gitgrs_worker::Task;
use std::sync::Arc;

/// A file of a diff.
pub(crate) struct FileBlock {
    pub(crate) change: Arc<FileChange>,
    pub(crate) extent: Option<Extent>,
    pub(crate) is_open: bool,
    /// How the user wants to see this one, if not like the others.
    pub(crate) mode: Option<TextDiffMode>,
    body: Body,
}

enum Body {
    /// Nobody has looked at it yet.
    Unread,
    Reading(Task<Comparison, GitError>),
    Text(Box<TextBody>),
    Notice(String),
}

/// A text diff on screen.
struct TextBody {
    diff: Arc<TextDiff>,
    mode: TextDiffMode,
    columns: Vec<Column>,
    colours: Colours,
}

struct Column {
    rows: Arc<DiffRows>,
    area: TextArea,
}

/// How a file is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FileStyle {
    pub(crate) options: DiffOptions,
    pub(crate) mode: TextDiffMode,
    pub(crate) wraps: bool,
    pub(crate) marks_parts: bool,
    pub(crate) scheme: Option<Scheme>,
}

impl Column {
    fn new(diff: &Arc<TextDiff>, side: Side) -> Self {
        let rows = Arc::new(DiffRows::new(Arc::clone(diff), side));
        Self {
            area: TextArea::new(Arc::clone(&rows) as Arc<_>),
            rows,
        }
    }
}

impl TextBody {
    fn new(diff: TextDiff, mode: TextDiffMode) -> Self {
        let diff = Arc::new(diff);
        Self {
            columns: Self::columns(&diff, mode),
            diff,
            mode,
            colours: Colours::default(),
        }
    }

    fn columns(diff: &Arc<TextDiff>, mode: TextDiffMode) -> Vec<Column> {
        let sides: &[Side] = match mode {
            TextDiffMode::Unified => &[Side::Both],
            TextDiffMode::Split => &[Side::Only(Version::Old), Side::Only(Version::New)],
        };
        sides.iter().map(|side| Column::new(diff, *side)).collect()
    }

    /// Have the syntax of both versions coloured.
    fn colour(&mut self, env: &Env<'_>, change: &FileChange, scheme: Option<Scheme>) {
        if self.diff.is_converted {
            return;
        }
        if let Some(file) = &change.old {
            self.colours
                .old
                .update(env, scheme, &file.path, &self.diff.old);
        }
        if let Some(file) = &change.new {
            self.colours
                .new
                .update(env, scheme, &file.path, &self.diff.new);
        }
    }
}

impl FileBlock {
    pub(crate) fn new(change: FileChange, is_open: bool) -> Self {
        Self {
            change: Arc::new(change),
            extent: None,
            is_open,
            mode: None,
            body: Body::Unread,
        }
    }

    /// Compare the versions again when the file is next seen.
    pub(crate) fn forget(&mut self) {
        self.body = Body::Unread;
    }

    /// Whether there is text that can be shown in two ways.
    pub(crate) fn has_text(&self) -> bool {
        matches!(self.body, Body::Text(_))
    }

    /// The height of what is under the header. It is a guess until the file has been read.
    pub(crate) fn height(&self, grid: &Grid) -> u64 {
        let rows = |count: u32| u64::from(count).saturating_mul(grid.row_height().into());
        match &self.body {
            _ if !self.is_open => 0,
            Body::Text(body) => {
                let heights = body.columns.iter().map(|column| column.area.height(grid));
                heights.max().unwrap_or_default()
            }
            Body::Notice(_) => rows(2),
            Body::Unread | Body::Reading(_) => match self.extent {
                Some(Extent::Lines(stat)) => rows(stat.total().saturating_add(7)),
                Some(Extent::Binary) | None => rows(2),
            },
        }
    }

    /// Start to read the file, and take over the result.
    pub(crate) fn poll(&mut self, env: &Env<'_>, repository: &Repository, style: &FileStyle) {
        if matches!(self.body, Body::Unread) {
            let (repository, change) = (repository.clone(), Arc::clone(&self.change));
            let options = style.options;
            let task = env
                .spawner
                .spawn(move |_, _| read(&mut repository.content_reader()?, &change, options));
            self.body = Body::Reading(task);
        }
        let mode = self.mode.unwrap_or(style.mode);
        let result = match &mut self.body {
            Body::Reading(task) => task.poll(),
            Body::Text(body) => {
                if body.mode != mode {
                    body.mode = mode;
                    body.columns = TextBody::columns(&body.diff, mode);
                }
                body.colour(env, &self.change, style.scheme);
                None
            }
            Body::Unread | Body::Notice(_) => None,
        };
        match result {
            Some(Ok(Comparison::Text(diff))) => {
                self.body = Body::Text(Box::new(TextBody::new(diff, mode)));
            }
            Some(Ok(Comparison::Notice(text))) => self.body = Body::Notice(text),
            Some(Err(error)) => self.body = Body::Notice(error.to_string()),
            None => {}
        }
    }

    /// What to say instead of showing lines.
    pub(crate) fn notice(&self) -> Option<&str> {
        match &self.body {
            Body::Notice(text) => Some(text),
            Body::Unread | Body::Reading(_) => Some("Loading…"),
            Body::Text(_) => None,
        }
    }

    /// Draw the lines. Returns the response of each column.
    pub(crate) fn show_text(
        &mut self,
        ui: &Ui,
        env: &Env<'_>,
        id: Id,
        whole: &Area<'_>,
        marks_parts: bool,
    ) -> Vec<Response> {
        let Body::Text(body) = &mut self.body else {
            return Vec::new();
        };
        let TextBody {
            columns, colours, ..
        } = &mut **body;
        #[expect(clippy::cast_precision_loss, reason = "there are two columns at most")]
        let width = (whole.right - whole.left) / columns.len().max(1) as f32;
        let mut left = whole.left;
        let mut responses = Vec::new();
        for (index, column) in columns.iter_mut().enumerate() {
            let area = Area {
                id: id.with(index),
                left,
                right: left + width,
                ..*whole
            };
            left += width;
            let style = DiffStyle {
                rows: &column.rows,
                colours,
                theme: env.theme,
                marks_parts,
                is_selected: &|_, _| false,
            };
            responses.push(column.area.show(ui, env, &area, &style).response);
        }
        responses
    }

    pub(crate) fn clear_selection(&mut self, kept: Option<usize>) {
        if let Body::Text(body) = &mut self.body {
            let columns = body.columns.iter_mut().enumerate();
            for (_, column) in columns.filter(|(index, _)| Some(*index) != kept) {
                column.area.clear_selection();
            }
        }
    }

    pub(crate) fn selected_text(&self) -> Option<String> {
        let Body::Text(body) = &self.body else {
            return None;
        };
        let mut columns = body.columns.iter();
        columns.find_map(|column| column.area.selected_text())
    }
}
