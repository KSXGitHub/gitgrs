//! The files that differ between two states of a repository.

pub(crate) use options::{show_options, show_staging_options};
pub(crate) use selection::{Offer, PickedFile, Role};
pub(crate) use summary::Summary;

use crate::{
    env::{Effect, Env, WindowCommand},
    keyboard::outline_area,
    repository::links::MessageLinks,
    scroll::{Scroll, View, focus_on_touch},
    syntax::preferred_scheme,
    text::{Area, AreaResponse, Grid, PlainRows, ProseStyle, TextArea, copy_menu, plain_area},
    theme::{TEXT_SIZE, Theme},
    widget::inside,
};
use content::{DiffOptions, Extent};
use egui::{Align2, Button, Event, FontId, Id, Pos2, Rect, Response, TextWrapMode, Ui, pos2, vec2};
use file::{FileBlock, FileStyle};
use gitgrs_diff::{Text, Whitespace};
use gitgrs_git::{FileChange, GitError, Repository, TextEncoding};
use gitgrs_settings::{DiffText, TextDiffMode};
use gitgrs_viewport::block_at;
use gitgrs_worker::Stream;
use image::Pane;
use std::{collections::VecDeque, sync::Arc};
use step::{Cursor, Goal, Step};

mod content;
mod file;
mod header;
mod image;
mod menu;
mod options;
mod rows;
mod selection;
mod step;
mod summary;

/// What is left free under the message, in points.
const MESSAGE_MARGIN: u64 = 10;

/// How a diff is shown.
#[derive(Clone, Copy)]
pub(crate) struct DiffSettings<'view> {
    pub(crate) text: DiffText,
    pub(crate) mode: TextDiffMode,
    pub(crate) ignores_whitespace: bool,
    pub(crate) marks_parts: bool,
    pub(crate) shows_whole_file: bool,
    pub(crate) links: &'view MessageLinks,
}

/// The list of files, each of which can be opened to see its lines.
pub(crate) struct DiffView {
    source: Source,
    /// A text above the files.
    message: Option<Message>,
    files: Vec<FileBlock>,
    scroll: Scroll,
    counting: Option<Stream<(usize, Extent), GitError>>,
    options: DiffOptions,
    /// The text that has the focus.
    active: Option<Key>,
    walk: Walk,
    anchor: Anchor,
}

/// How the keyboard goes from change to change.
#[derive(Default)]
struct Walk {
    /// The change that it is at.
    cursor: Option<Cursor>,
    goal: Option<Goal>,
    steps: VecDeque<Step>,
}

/// What keeps its place while the files around it change their height.
#[derive(Default)]
struct Anchor {
    /// The file at the top of the screen, unless the message is there.
    first: Option<usize>,
    /// The file to have at the top, whatever becomes of those above it.
    kept: Option<usize>,
}

struct Source {
    /// What tells the diff from another one on screen.
    id: Id,
    repository: Repository,
}

struct Message {
    rows: Arc<PlainRows>,
    area: TextArea,
}

/// One of the texts of a diff.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Key {
    Message,
    File { file: usize, column: usize },
}

impl DiffSettings<'_> {
    fn options(&self) -> DiffOptions {
        let context = self.text.context_lines.get();
        DiffOptions {
            context: (!self.shows_whole_file).then_some(context),
            whitespace: if self.ignores_whitespace {
                Whitespace::Ignore
            } else {
                Whitespace::Compare
            },
        }
    }

    fn style(&self, env: &Env<'_>) -> FileStyle {
        FileStyle {
            options: self.options(),
            mode: self.mode,
            folds: self.shows_whole_file.then(|| self.text.context_lines.get()),
            wraps: self.text.wrap,
            marks_parts: self.marks_parts,
            scheme: preferred_scheme(env),
        }
    }
}

/// Draw what is said in the place of the lines of a file, and a button if they wait for the user
/// to ask for them.
fn show_notice(ui: &mut Ui, file: &mut FileBlock, position: Pos2, theme: &Theme) {
    let Some(notice) = file.notice() else {
        return;
    };
    let font = FontId::proportional(TEXT_SIZE);
    let painter = ui.painter();
    let place = painter.text(position, Align2::LEFT_CENTER, notice, font, theme.ink.dim);
    if !file.is_held_back() {
        return;
    }
    let corner = pos2(place.right() + 12.0, place.center().y - 13.0);
    let rect = Rect::from_min_size(corner, vec2(150.0, 26.0));
    let button = Button::new("Show the changes").wrap_mode(TextWrapMode::Extend);
    if ui.put(rect, button).clicked() {
        file.show_all();
    }
}

impl DiffView {
    pub(crate) fn new(repository: Repository) -> Self {
        Self {
            source: Source {
                id: Id::unique("diff"),
                repository,
            },
            message: None,
            files: Vec::new(),
            scroll: Scroll::default(),
            counting: None,
            options: DiffOptions::default(),
            active: None,
            walk: Walk::default(),
            anchor: Anchor::default(),
        }
    }

    /// Tell it from another diff that is on screen as well.
    pub(crate) fn named(mut self, name: &str) -> Self {
        self.source.id = self.source.id.with(name);
        self
    }

    /// Show a text above the files.
    pub(crate) fn set_message(&mut self, text: &str) {
        let text = Text::try_from(text.as_bytes().to_vec()).unwrap_or_default();
        let (rows, area) = plain_area(text, TextEncoding::default());
        self.message = Some(Message { rows, area });
    }

    /// Show other files.
    pub(crate) fn set_files(&mut self, files: Vec<FileChange>, are_open: bool, env: &Env<'_>) {
        let files = files.into_iter().map(|file| FileBlock::new(file, are_open));
        self.files = files.collect();
        self.walk = Walk::default();
        self.anchor = Anchor::default();
        self.count_lines(env);
    }

    fn count_lines(&mut self, env: &Env<'_>) {
        let files = self.files.iter().map(|file| Arc::clone(&file.change));
        let (repository, files) = (self.source.repository.clone(), files.collect());
        let whitespace = self.options.whitespace;
        self.counting = Some(summary::count(repository, files, whitespace, env));
    }

    pub(crate) fn file_count(&self) -> usize {
        self.files.len()
    }

    pub(crate) fn are_all_open(&self) -> bool {
        self.files.iter().all(|file| file.is_open)
    }

    /// Show or hide the lines of every file. The one at the top stays there.
    pub(crate) fn open_all(&mut self, is_open: bool) {
        self.anchor.kept = self.anchor.first;
        for file in &mut self.files {
            file.is_open = is_open;
        }
    }

    fn poll(&mut self, env: &Env<'_>, options: DiffOptions) {
        if self.options != options {
            let is_recount = self.options.whitespace != options.whitespace;
            self.options = options;
            self.files.iter_mut().for_each(FileBlock::forget);
            if is_recount {
                self.count_lines(env);
            }
        }
        if let Some(counting) = &mut self.counting {
            for (index, extent) in counting.drain() {
                if let Some(file) = self.files.get_mut(index) {
                    file.extent = Some(extent);
                }
            }
            if counting.poll_end().is_some() {
                self.counting = None;
            }
        }
    }

    /// Where the message and each of the files end, in points from the top.
    fn ends(&self, grid: &Grid, pane: Pane) -> Vec<u64> {
        let message = self
            .message
            .as_ref()
            .map(|message| message.area.height(grid));
        let message = message.map(|height| height.saturating_add(MESSAGE_MARGIN));
        let mut end = message.unwrap_or_default();
        let mut ends = vec![end];
        for file in &self.files {
            end = end.saturating_add(header::HEIGHT.into());
            end = end.saturating_add(file.height(grid, pane));
            ends.push(end);
        }
        ends
    }

    /// Draw what is on screen.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        env: &mut Env<'_>,
        settings: &DiffSettings<'_>,
    ) {
        let style = settings.style(env);
        self.poll(env, style.options);
        let grid = Grid::preferred(ui.painter(), env.preferences, settings.text);
        let pane = Pane {
            width: rect.width(),
            pixels_per_point: ui.pixels_per_point(),
        };
        self.scroll.react_to_keys(ui, rect, self.source.id);
        let ends = self.ends(&grid, pane);
        if let Some(top) = self.anchor.kept.take().and_then(|file| ends.get(file)) {
            self.scroll.jump(*top);
        }
        self.move_cursor(&ends, &grid, rect.height());
        let content = ends.last().copied().unwrap_or_default();
        let content = content.saturating_add(MESSAGE_MARGIN);
        let view = self.scroll.view(ui, rect, content);
        self.release_pictures(&ends, &view);
        let ui = &mut inside(ui, rect);
        let first = block_at(&ends, view.range().start);
        self.anchor.first = self.first_file(&ends, first, view.range().start);
        for (block, end) in ends.iter().enumerate().skip(first) {
            let before = block.checked_sub(1);
            let top = before
                .and_then(|before| ends.get(before))
                .copied()
                .unwrap_or_default();
            if top >= view.range().end {
                break;
            }
            match before {
                None => self.show_message(ui, env, &view, &grid, settings.links),
                Some(file) => self.show_file(ui, env, &view, &grid, &style, file, top..*end),
            }
        }
        self.scroll
            .bar(ui, self.source.id, &view, content, env.theme);
        outline_area(ui, rect, self.source.id, env.theme);
        self.copy(ui, env);
    }

    /// The first file whose header is whole. That of an open one is always in sight.
    fn first_file(&self, ends: &[u64], block: usize, top: u64) -> Option<usize> {
        let file = block.checked_sub(1)?;
        let is_open = self.files.get(file)?.is_open;
        let is_whole = ends.get(file).is_some_and(|start| *start >= top);
        let next = || {
            file.saturating_add(1)
                .min(self.files.len().saturating_sub(1))
        };
        Some(if is_open || is_whole { file } else { next() })
    }

    /// Give back the memory of pictures that are far from the screen or not shown.
    fn release_pictures(&mut self, ends: &[u64], view: &View) {
        let screen = view.range();
        let distance = screen.end.saturating_sub(screen.start).saturating_mul(2);
        let near = screen.start.saturating_sub(distance)..screen.end.saturating_add(distance);
        let spans = ends.iter().zip(ends.iter().skip(1));
        for (file, (top, bottom)) in self.files.iter_mut().zip(spans) {
            let is_near = *top < near.end && *bottom > near.start;
            if file.image.is_loaded() && !(is_near && file.is_open && file.shows_image()) {
                file.image.release();
            }
        }
    }

    fn show_message(
        &mut self,
        ui: &Ui,
        env: &mut Env<'_>,
        view: &View,
        grid: &Grid,
        links: &MessageLinks,
    ) {
        let Some(message) = &mut self.message else {
            return;
        };
        let area = Area {
            id: self.source.id.with("message"),
            view,
            top: 0,
            left: view.rect.left() + 6.0,
            right: view.rect.right() - 6.0,
            grid,
            wraps: true,
            selects_text: true,
        };
        let style = ProseStyle {
            rows: &message.rows,
            links,
            theme: env.theme,
        };
        let AreaResponse { response, link, .. } = message.area.show(ui, env, &area, &style);
        if let Some(link) = link.filter(|_| response.clicked()) {
            env.command(WindowCommand::OpenUri(link));
        }
        copy_menu(&response, || self.selected_text(), env);
        self.react_to_drag(ui, &response, Key::Message, view);
    }

    #[expect(clippy::too_many_arguments, reason = "what a frame is made of")]
    fn show_file(
        &mut self,
        ui: &mut Ui,
        env: &mut Env<'_>,
        view: &View,
        grid: &Grid,
        style: &FileStyle,
        index: usize,
        span: std::ops::Range<u64>,
    ) {
        let Some(file) = self.files.get_mut(index) else {
            return;
        };
        let id = self.source.id.with("file").with(index);
        let mut responses = Vec::new();
        let body_top = span.start.saturating_add(header::HEIGHT.into());
        if file.is_open && span.end > view.range().start {
            file.poll(env, &self.source.repository, style);
            let area = Area {
                id,
                view,
                top: body_top,
                left: view.rect.left(),
                right: view.rect.right(),
                grid,
                wraps: style.wraps,
                selects_text: !file.picks_lines(),
            };
            responses = file.show_text(ui, env, id, &area, style);
            if file.shows_image() {
                let bottom = span.end;
                let rect = view.rect.x_range();
                let rect = Rect::from_x_y_ranges(rect, view.y(body_top)..=view.y(bottom));
                file.image.show(ui, rect, env);
            }
            let position = pos2(view.rect.left() + 116.0, view.y(body_top) + grid.cell.y);
            show_notice(ui, file, position, env.theme);
        }
        // The header stays in sight as long as any of the lines under it.
        let lowest = span.end.saturating_sub(header::HEIGHT.into());
        let top = span.start.max(view.range().start).min(lowest);
        let size = vec2(view.rect.width(), header::HEIGHT as f32);
        let rect = Rect::from_min_size(pos2(view.rect.left(), view.y(top)), size);
        let response = header::show(ui, rect, id.with("header"), file, style.mode, env.theme);
        menu::show(
            &response,
            file,
            &self.source.repository,
            style.folds.is_some(),
            env,
        );
        if response.clicked() {
            file.is_open = !file.is_open;
            if top > span.start {
                self.scroll.jump(span.start);
            }
        }
        self.react_to_columns(ui, env, index, &responses, view);
    }

    fn react_to_columns(
        &mut self,
        ui: &Ui,
        env: &mut Env<'_>,
        file: usize,
        responses: &[Response],
        view: &View,
    ) {
        if self.files.get(file).is_some_and(FileBlock::picks_lines) {
            self.show_pick_menu(responses, env);
        } else {
            for response in responses {
                copy_menu(response, || self.selected_text(), env);
            }
        }
        for (column, response) in responses.iter().enumerate() {
            self.react_to_drag(ui, response, Key::File { file, column }, view);
        }
    }

    /// Have the keys scroll the diff.
    pub(crate) fn take_focus(&self, ui: &Ui) {
        ui.memory_mut(|memory| memory.request_focus(self.source.id));
    }

    /// Keep at most one text selected, and scroll when the pointer drags beyond the edge.
    fn react_to_drag(&mut self, ui: &Ui, response: &Response, key: Key, view: &View) {
        focus_on_touch(ui, response, self.source.id);
        if !response.is_pointer_button_down_on() {
            return;
        }
        if self.active != Some(key) {
            self.active = Some(key);
            if let Some(message) = self.message.as_mut().filter(|_| key != Key::Message) {
                message.area.clear_selection();
            }
            for (index, file) in self.files.iter_mut().enumerate() {
                let kept = match key {
                    Key::File { file, column } if file == index => Some(column),
                    _ => None,
                };
                file.clear_selection(kept);
            }
        }
        self.scroll.follow(ui, response, view);
    }

    fn selected_text(&self) -> Option<String> {
        match self.active? {
            Key::Message => self.message.as_ref()?.area.selected_text(),
            Key::File { file, .. } => self.files.get(file)?.selected_text(),
        }
    }

    /// Put the selected text where others can get it.
    fn copy(&self, ui: &Ui, env: &mut Env<'_>) {
        let (is_copy, is_released) = ui.input(|input| {
            let is_copy = input
                .events
                .iter()
                .any(|event| matches!(event, Event::Copy));
            (is_copy, input.pointer.primary_released())
        });
        let is_typing = ui.ctx().text_edit_focused();
        if is_copy
            && !is_typing
            && let Some(text) = self.picked_text().or_else(|| self.selected_text())
        {
            env.emit(Effect::CopyText(text));
        }
        if is_released && let Some(text) = self.selected_text() {
            env.command(WindowCommand::SetPrimarySelection(text));
        }
    }
}

#[cfg(test)]
mod tests;
