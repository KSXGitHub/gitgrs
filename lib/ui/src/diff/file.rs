use super::{
    content::{Comparison, DiffOptions, Extent, MOST_LINES, TextDiff, read},
    image::{ImageDiff, Pane},
    rows::{Colours, DiffRows, DiffStyle, Side},
    selection::{Picks, Role},
};
use crate::{
    env::Env,
    picture::format_of,
    syntax::Code,
    text::{Area, AreaResponse, Grid, TextArea},
};
use egui::{Id, Response, Ui};
use gitgrs_diff::{Folding, Version};
use gitgrs_git::{FileChange, GitError, Repository};
use gitgrs_highlight::Scheme;
use gitgrs_settings::TextDiffMode;
use gitgrs_worker::{JobResult, Task};
use std::{collections::BTreeSet, sync::Arc};

pub(crate) struct FileBlock {
    pub(crate) change: Arc<FileChange>,
    pub(crate) extent: Option<Extent>,
    pub(crate) is_open: bool,
    pub(super) wishes: Wishes,
    /// The block that the keyboard is at.
    pub(crate) current: Option<usize>,
    body: Body,
    pub(crate) role: Role,
    pub(crate) picks: Picks,
    pub(super) renewal: Renewal,
    pub(super) image: ImageDiff,
}

/// What the user has asked for about one file.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wishes {
    /// How to show this one, if not like the others.
    pub(super) mode: Option<TextDiffMode>,
    /// Show it however much there is.
    shows_all: bool,
}

/// Whether the body shows what the file holds now.
#[derive(Default)]
pub(super) enum Renewal {
    #[default]
    Done,
    /// The file may have changed since.
    Due,
    /// Nothing is found if it has not.
    Running(Task<Option<Comparison>, GitError>),
}

enum Body {
    /// Nobody has looked at it yet.
    Unread,
    Reading(Task<Comparison, GitError>),
    Text(Box<TextBody>),
    /// There is nothing but the pictures.
    Picture,
    /// It waits for the user to ask for it.
    Large(String),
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
        picks: &Picks,
    ) -> Option<(Response, Option<usize>)> {
        let column = self.columns.get_mut(index)?;
        let style = DiffStyle {
            rows: &column.rows,
            colours: &self.colours,
            theme: env.theme,
            marks_parts,
            current,
            is_selected: &|version, line| picks.lines.contains(version, line),
        };
        let AreaResponse {
            response, button, ..
        } = column.area.show(ui, env, area, &style);
        let button = button.filter(|_| response.clicked());
        let fold = button.and_then(|row| column.rows.fold(row));
        Some((response, fold.map(|fold| fold.block)))
    }

    /// Let the mouse select lines of a column.
    fn pick(&self, ui: &Ui, response: &Response, index: usize, area: &Area<'_>, picks: &mut Picks) {
        if let Some(Column { rows, area: text }) = self.columns.get(index) {
            picks.react(ui, response, (index, rows), |height| {
                text.row_at(area, height)
            });
        }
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
        let Self { diff, colours, .. } = self;
        let versions = [
            (&change.old, Version::Old, &mut colours.old),
            (&change.new, Version::New, &mut colours.new),
        ];
        for (file, version, syntax) in versions {
            if let Some(file) = file {
                let code = Code {
                    path: &file.path,
                    text: diff.text(version),
                    encoding: diff.encoding(version),
                };
                syntax.update(env, scheme, code);
            }
        }
    }
}

impl FileBlock {
    pub(crate) fn new(change: impl Into<Arc<FileChange>>, is_open: bool) -> Self {
        Self {
            change: change.into(),
            extent: None,
            is_open,
            wishes: Wishes::default(),
            current: None,
            body: Body::Unread,
            role: Role::default(),
            picks: Picks::default(),
            renewal: Renewal::Done,
            image: ImageDiff::default(),
        }
    }

    /// Compare the versions again when the file is next seen.
    pub(crate) fn forget(&mut self) {
        // No option changes what is shown of a picture.
        if !matches!(self.body, Body::Picture) {
            self.body = Body::Unread;
        }
        self.renewal = Renewal::Done;
        self.picks.clear();
    }

    /// The text that is shown, if its lines are those of the file.
    pub(super) fn diff(&self) -> Option<&Arc<TextDiff>> {
        match &self.body {
            Body::Text(body) if !body.diff.is_converted => Some(&body.diff),
            _ => None,
        }
    }

    /// Whether the mouse selects lines rather than text.
    pub(super) fn picks_lines(&self) -> bool {
        self.role == Role::Lines && self.diff().is_some() && !self.shows_image()
    }

    /// Show the lines in a mode, or the picture for none.
    pub(super) fn choose(&mut self, mode: Option<TextDiffMode>) {
        self.image.is_chosen = mode.is_none();
        match mode {
            Some(_) => self.wishes.mode = mode,
            // Nobody sees what is selected behind a picture.
            None => self.picks.clear(),
        }
    }

    /// Whether there is a picture of what the text describes.
    pub(super) fn has_drawing(&self) -> bool {
        matches!(self.body, Body::Text(_)) && format_of(&self.change).is_some()
    }

    pub(super) fn shows_image(&self) -> bool {
        matches!(self.body, Body::Picture) || (self.image.is_chosen && self.has_drawing())
    }

    /// Read the file again if it may have changed. What was read before stays until then.
    fn renew_body(&mut self, env: &Env<'_>, repository: &Repository, style: &FileStyle) {
        match &mut self.renewal {
            Renewal::Done => {}
            Renewal::Due if matches!(self.body, Body::Unread | Body::Reading(_)) => self.forget(),
            Renewal::Due => {
                let (repository, change) = (repository.clone(), Arc::clone(&self.change));
                let (shown, options) = (self.diff().cloned(), style.options);
                let is_picture = matches!(self.body, Body::Picture);
                let shows_all = self.wishes.shows_all;
                let job = move |_: &_, _: &_| {
                    let reader = &mut repository.content_reader()?;
                    let comparison = read(reader, &change, options, shows_all)?;
                    let is_same = match (&comparison, shown) {
                        (Comparison::Text(diff), Some(shown)) => diff.is_like(&shown),
                        (Comparison::Picture, _) => is_picture,
                        _ => false,
                    };
                    Ok((!is_same).then_some(comparison))
                };
                self.renewal = Renewal::Running(env.spawner.spawn(job));
            }
            Renewal::Running(task) => {
                let Some(result) = task.poll() else {
                    return;
                };
                self.renewal = Renewal::Done;
                if let Some(result) = result.transpose() {
                    self.picks.clear();
                    self.show(result, self.look(style));
                }
            }
        }
    }

    fn show(&mut self, result: JobResult<Comparison, GitError>, look: Look) {
        self.body = match result {
            Ok(Comparison::Text(diff)) => Body::Text(Box::new(TextBody::new(diff, look))),
            Ok(Comparison::Picture) => Body::Picture,
            Ok(Comparison::Large(text)) => Body::Large(text),
            Ok(Comparison::Notice(text)) => Body::Notice(text),
            Err(error) => Body::Notice(error.to_string()),
        };
    }

    /// Whether there is text that can be shown in two ways.
    pub(crate) fn has_text(&self) -> bool {
        matches!(self.body, Body::Text(_))
    }

    /// How many blocks of changed lines there are, once that is known.
    pub(crate) fn block_count(&self) -> Option<usize> {
        match &self.body {
            _ if self.shows_image() => Some(0),
            Body::Text(body) => Some(body.diff.blocks.len()),
            Body::Picture | Body::Large(_) | Body::Notice(_) => Some(0),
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
    pub(crate) fn height(&self, grid: &Grid, pane: Pane) -> u64 {
        let rows = |count: u32| u64::from(count).saturating_mul(grid.row_height().into());
        match &self.body {
            _ if !self.is_open => 0,
            _ if self.shows_image() => self.image.height(pane).unwrap_or(rows(2)),
            Body::Text(body) => {
                let heights = body.columns.iter().map(|column| column.area.height(grid));
                heights.max().unwrap_or_default()
            }
            Body::Picture | Body::Large(_) | Body::Notice(_) => rows(2),
            Body::Unread | Body::Reading(_) => match self.extent {
                Some(Extent::Lines(stat)) if stat.total() <= MOST_LINES => {
                    rows(stat.total().saturating_add(7))
                }
                _ => rows(2),
            },
        }
    }

    /// Start to read the file, and take over the result.
    pub(crate) fn poll(&mut self, env: &Env<'_>, repository: &Repository, style: &FileStyle) {
        self.renew_body(env, repository, style);
        if matches!(self.body, Body::Unread) {
            let (repository, change) = (repository.clone(), Arc::clone(&self.change));
            let options = style.options;
            let shows_all = self.wishes.shows_all;
            let task = env.spawner.spawn(move |_, _| {
                read(
                    &mut repository.content_reader()?,
                    &change,
                    options,
                    shows_all,
                )
            });
            self.body = Body::Reading(task);
        }
        let look = self.look(style);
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
            Body::Unread | Body::Picture | Body::Large(_) | Body::Notice(_) => None,
        };
        if let Some(result) = result {
            self.show(result, look);
        }
        if self.shows_image() {
            self.image.poll(env, repository, &self.change);
        }
    }

    fn look(&self, style: &FileStyle) -> Look {
        Look {
            mode: self.wishes.mode.unwrap_or(style.mode),
            folds: style.folds,
        }
    }

    /// Whether the lines wait until the user asks for them.
    pub(super) fn is_held_back(&self) -> bool {
        matches!(self.body, Body::Large(_))
    }

    /// Show the lines, however many there are.
    pub(super) fn show_all(&mut self) {
        self.wishes.shows_all = true;
        self.forget();
    }

    /// What to say instead of showing lines.
    pub(crate) fn notice(&self) -> Option<&str> {
        match &self.body {
            _ if self.shows_image() => (!self.image.is_known()).then_some("Loading…"),
            Body::Notice(_) if self.role == Role::DeletedThere => {
                Some("The other side has deleted this file. Stage it to keep it.")
            }
            Body::Large(text) | Body::Notice(text) => Some(text),
            Body::Unread | Body::Reading(_) => Some("Loading…"),
            Body::Text(_) | Body::Picture => None,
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
        let (picks_lines, shows_image) = (self.picks_lines(), self.shows_image());
        let Body::Text(body) = &mut self.body else {
            return Vec::new();
        };
        if shows_image {
            return Vec::new();
        }
        let count = body.columns.len();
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
            let picks = &mut self.picks;
            if let Some((response, fold)) = body.show_column(ui, env, index, &area, marks, picks) {
                if picks_lines {
                    body.pick(ui, &response, index, &area, picks);
                }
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

#[cfg(test)]
mod tests;
