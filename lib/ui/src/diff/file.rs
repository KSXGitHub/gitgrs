use super::{
    content::{Comparison, DiffOptions, Extent, TextDiff, read},
    rows::{Colours, DiffRows, DiffStyle, Side},
};
use crate::{
    env::Env,
    text::{Area, AreaResponse, Grid, TextArea},
};
use egui::{Id, Response, Ui};
use gitgrs_diff::{Folding, Version};
use gitgrs_git::{FileChange, GitError, Repository};
use gitgrs_highlight::Scheme;
use gitgrs_settings::TextDiffMode;
use gitgrs_worker::Task;
use std::{collections::BTreeSet, sync::Arc};

/// A file of a diff.
pub(crate) struct FileBlock {
    pub(crate) change: Arc<FileChange>,
    pub(crate) extent: Option<Extent>,
    pub(crate) is_open: bool,
    /// How the user wants to see this one, if not like the others.
    pub(crate) mode: Option<TextDiffMode>,
    /// The block that the keyboard is at.
    pub(crate) current: Option<usize>,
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
    look: Look,
    /// The folds that are open, by the index of the block after them.
    open: BTreeSet<usize>,
    columns: Vec<Column>,
    colours: Colours,
}

/// What the rows of a file depend on, apart from its lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Look {
    mode: TextDiffMode,
    folds: Option<u32>,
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
    /// For a whole file, how many unchanged lines around a change are never hidden.
    pub(crate) folds: Option<u32>,
    pub(crate) wraps: bool,
    pub(crate) marks_parts: bool,
    pub(crate) scheme: Option<Scheme>,
}

impl Column {
    fn new(diff: &Arc<TextDiff>, side: Side, folding: Option<Folding<'_>>) -> Self {
        let rows = Arc::new(DiffRows::new(Arc::clone(diff), side, folding));
        Self {
            area: TextArea::new(Arc::clone(&rows) as Arc<_>),
            rows,
        }
    }
}

impl TextBody {
    /// Draw a column. Returns its response, and the fold whose button was clicked.
    fn show_column(
        &mut self,
        ui: &Ui,
        env: &Env<'_>,
        index: usize,
        area: &Area<'_>,
        (marks_parts, current): (bool, Option<usize>),
    ) -> Option<(Response, Option<usize>)> {
        let column = self.columns.get_mut(index)?;
        let style = DiffStyle {
            rows: &column.rows,
            colours: &self.colours,
            theme: env.theme,
            marks_parts,
            current,
            is_selected: &|_, _| false,
        };
        let AreaResponse {
            response, button, ..
        } = column.area.show(ui, env, area, &style);
        let button = button.filter(|_| response.clicked());
        let fold = button.and_then(|row| column.rows.fold(row));
        Some((response, fold.map(|fold| fold.block)))
    }

    fn new(diff: TextDiff, look: Look) -> Self {
        let mut body = Self {
            columns: Vec::new(),
            diff: Arc::new(diff),
            look,
            open: BTreeSet::new(),
            colours: Colours::default(),
        };
        body.arrange();
        body
    }

    /// Make the rows again.
    fn arrange(&mut self) {
        let sides: &[Side] = match self.look.mode {
            TextDiffMode::Unified => &[Side::Both],
            TextDiffMode::Split => &[Side::Only(Version::Old), Side::Only(Version::New)],
        };
        let open = &self.open;
        let folding = self.look.folds.map(|context| Folding { context, open });
        let columns = sides.iter();
        self.columns = columns
            .map(|side| Column::new(&self.diff, *side, folding))
            .collect();
    }

    fn toggle_fold(&mut self, block: usize) {
        if !self.open.remove(&block) {
            self.open.insert(block);
        }
        self.arrange();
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
            current: None,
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

    /// How many blocks of changed lines there are, once that is known.
    pub(crate) fn block_count(&self) -> Option<usize> {
        match &self.body {
            Body::Text(body) => Some(body.diff.blocks.len()),
            Body::Notice(_) => Some(0),
            Body::Unread | Body::Reading(_) => None,
        }
    }

    /// Where a block starts, in points under the header.
    pub(crate) fn top_of(&self, block: usize, grid: &Grid) -> Option<u64> {
        let Body::Text(body) = &self.body else {
            return None;
        };
        let Column { rows, area } = body.columns.first()?;
        Some(area.top_of(rows.row_of(block)?, grid))
    }

    /// Show or hide the unchanged lines of a whole file.
    pub(crate) fn open_folds(&mut self, is_open: bool) {
        if let Body::Text(body) = &mut self.body {
            let blocks = 0..=body.diff.blocks.len();
            body.open = blocks.filter(|_| is_open).collect();
            body.arrange();
        }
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
        let look = Look {
            mode: self.mode.unwrap_or(style.mode),
            folds: style.folds,
        };
        let result = match &mut self.body {
            Body::Reading(task) => task.poll(),
            Body::Text(body) => {
                if body.look != look {
                    body.look = look;
                    body.arrange();
                }
                body.colour(env, &self.change, style.scheme);
                None
            }
            Body::Unread | Body::Notice(_) => None,
        };
        match result {
            Some(Ok(Comparison::Text(diff))) => {
                self.body = Body::Text(Box::new(TextBody::new(diff, look)));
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
        style: &FileStyle,
    ) -> Vec<Response> {
        let Body::Text(body) = &mut self.body else {
            return Vec::new();
        };
        let count = body.columns.len();
        #[expect(clippy::cast_precision_loss, reason = "there are two columns at most")]
        let width = (whole.right - whole.left) / count.max(1) as f32;
        let mut left = whole.left;
        let mut responses = Vec::new();
        let mut toggled = None;
        for index in 0..count {
            let area = Area {
                id: id.with(index),
                left,
                right: left + width,
                ..*whole
            };
            left += width;
            let marks = (style.marks_parts, self.current);
            if let Some((response, fold)) = body.show_column(ui, env, index, &area, marks) {
                toggled = toggled.or(fold);
                responses.push(response);
            }
        }
        if let Some(block) = toggled {
            body.toggle_fold(block);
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
