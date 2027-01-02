//! Selecting lines of a diff to do something with them.

use super::{
    DiffView,
    content::TextDiff,
    file::{FileBlock, Renewal},
    rows::DiffRows,
};
use crate::{
    env::{Effect, Env},
    notice::Notice,
    operation::Outcome,
    text::RowIndex,
    widget::context_menu,
};
use egui::{Button, CursorIcon, Response, Ui};
use gitgrs_diff::{Hunk, Line, Row, Selection, Text, Version};
use gitgrs_git::{Content, FileChange};
use gitgrs_patch::Direction;
use gitgrs_patch_file::write_change;
use std::{
    collections::HashMap,
    io::{self, Write},
    mem,
    ops::RangeInclusive,
    sync::Arc,
};

/// How many unchanged lines a patch has around each change, as in git.
const PATCH_CONTEXT: u32 = 3;

/// Why a patch cannot be copied.
const NOT_TEXT: &str = "A file in it is not UTF-8, and the clipboard only takes text.";

/// What a file is shown for.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Role {
    #[default]
    Shown,
    /// The user can select lines to do something with them.
    Lines,
    /// This side of a merge has deleted it, and the other side has changed it.
    DeletedHere,
    /// The other side of a merge has deleted it, and this side has changed it.
    DeletedThere,
}

/// A file to show, and what for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Offer {
    pub(crate) change: Arc<FileChange>,
    pub(crate) role: Role,
}

/// The selected lines of a file.
#[derive(Default)]
pub(crate) struct Picks {
    pub(super) lines: Selection,
    drag: Option<Drag>,
}

/// The last drag over the lines of a file, which stays for a click that extends it.
struct Drag {
    column: usize,
    start_row: RowIndex,
    last_row: RowIndex,
    /// Whether it selects lines, rather than the opposite.
    is_adding: bool,
    before: Selection,
}

/// The lines that the user has selected in a file.
pub(crate) struct PickedFile {
    pub(crate) change: Arc<FileChange>,
    diff: Arc<TextDiff>,
    lines: Selection,
}

fn range(one: RowIndex, other: RowIndex) -> RangeInclusive<usize> {
    one.min(other).0..=one.max(other).0
}

fn set(selection: &mut Selection, (version, line): (Version, Line), is_selected: bool) {
    let only = (line.0..line.0.saturating_add(1)).into();
    if is_selected {
        selection.insert(version, only);
    } else {
        selection.remove(version, only);
    }
}

impl Drag {
    /// Have the lines between the start and `row` selected, or the opposite. Lines that the
    /// pointer has left again are as they were before.
    fn move_to(&mut self, row: RowIndex, rows: &DiffRows, lines: &mut Selection) {
        let (old, new) = (
            range(self.start_row, self.last_row),
            range(self.start_row, row),
        );
        for row in old.filter(|row| !new.contains(row)).map(RowIndex) {
            if let Some((version, line)) = rows.changed_line(row) {
                let was_selected = self.before.contains(version, line);
                set(lines, (version, line), was_selected);
            }
        }
        // The rows that the pointer has not moved over since last time have been dealt with.
        let passed = range(self.last_row, row).filter(|row| new.contains(row));
        for row in passed.map(RowIndex) {
            if let Some(line) = rows.changed_line(row) {
                set(lines, line, self.is_adding);
            }
        }
        self.last_row = row;
    }
}

impl Picks {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// React to the mouse over one column of the file, where `row_at` says which row is at a
    /// height on screen.
    pub(super) fn react(
        &mut self,
        ui: &Ui,
        response: &Response,
        (column, rows): (usize, &DiffRows),
        row_at: impl Fn(f32) -> RowIndex,
    ) {
        if let Some(position) = response.hover_pos() {
            let is_header = matches!(rows.row(row_at(position.y)), Some(Row::Header(_)));
            ui.ctx().set_cursor_icon(if is_header {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Default
            });
        }
        let (is_pressed, is_down, extends) = ui.input(|input| {
            let pointer = &input.pointer;
            let extends = input.modifiers.shift;
            (pointer.primary_pressed(), pointer.primary_down(), extends)
        });
        let position = response.interact_pointer_pos();
        // A quick click is pressed and released within one frame.
        let is_tap = is_pressed && response.clicked();
        let is_held = is_down && response.is_pointer_button_down_on();
        let position = position.filter(|_| is_held || is_tap);
        let Some(row) = position.map(|position| row_at(position.y)) else {
            return;
        };
        let known = self.drag.as_mut().filter(|drag| drag.column == column);
        match known {
            Some(drag) if extends || !is_pressed => drag.move_to(row, rows, &mut self.lines),
            _ if is_pressed => self.start(column, row, rows),
            _ => {}
        }
    }

    fn start(&mut self, column: usize, row: RowIndex, rows: &DiffRows) {
        self.drag = None;
        if let Some(Row::Header(hunk)) = rows.row(row) {
            self.toggle_hunk(rows.diff(), hunk);
            return;
        }
        let line = rows.changed_line(row);
        let is_selected = line.is_some_and(|(version, line)| self.lines.contains(version, line));
        let mut drag = Drag {
            column,
            start_row: row,
            last_row: row,
            is_adding: !is_selected,
            before: self.lines.clone(),
        };
        drag.move_to(row, rows, &mut self.lines);
        self.drag = Some(drag);
    }

    /// Select every changed line of a hunk, or none if they are selected already.
    fn toggle_hunk(&mut self, diff: &TextDiff, hunk: usize) {
        let Some(hunk) = diff.hunks.get(hunk) else {
            return;
        };
        let is_complete =
            lines_of(diff, hunk).all(|(version, line)| self.lines.contains(version, line));
        for line in lines_of(diff, hunk) {
            set(&mut self.lines, line, !is_complete);
        }
    }
}

/// The changed lines of a hunk.
fn lines_of(diff: &TextDiff, hunk: &Hunk) -> impl Iterator<Item = (Version, Line)> {
    let blocks = diff.blocks.iter().skip(hunk.blocks.start);
    blocks.take(hunk.blocks.len()).flat_map(|block| {
        let old = block.old.iter().map(|line| (Version::Old, line));
        old.chain(block.new.iter().map(|line| (Version::New, line)))
    })
}

impl PickedFile {
    pub(super) fn new(change: Arc<FileChange>, diff: Arc<TextDiff>, lines: Selection) -> Self {
        Self {
            change,
            diff,
            lines,
        }
    }

    /// The old version with the selected lines changed.
    pub(crate) fn applied(&self) -> Vec<u8> {
        self.patch(Direction::Apply)
    }

    /// The new version with the selected lines as they were.
    pub(crate) fn undone(&self) -> Vec<u8> {
        self.patch(Direction::Undo)
    }

    fn patch(&self, direction: Direction) -> Vec<u8> {
        let TextDiff {
            old, new, blocks, ..
        } = &*self.diff;
        self.lines.patch(old, new, blocks, direction)
    }

    /// Whether both versions still hold what the user has seen.
    pub(crate) fn is_current(&self, old: &Content, new: &Content) -> bool {
        let is_same = |content: &Content, text: &Text| match content {
            Content::Missing => text.bytes().is_empty(),
            Content::Text(bytes) => bytes == text.bytes(),
            Content::Converted(_) | Content::Binary { .. } | Content::TooLarge { .. } => false,
        };
        is_same(old, &self.diff.old) && is_same(new, &self.diff.new)
    }

    /// Whether these are the bytes of the new version.
    pub(crate) fn holds_new(&self, bytes: &[u8]) -> bool {
        self.diff.new.bytes() == bytes
    }

    /// Write the selected lines as a patch.
    pub(crate) fn write_patch(&self, output: &mut impl Write) -> io::Result<()> {
        let applied = Text::try_from(self.applied()).map_err(io::Error::other)?;
        let FileChange { old, new, .. } = &*self.change;
        // The mode and the rest of a deleted file stay as they are.
        let kept = old
            .clone()
            .filter(|_| !applied.bytes().is_empty() || new.is_some());
        let change = FileChange {
            new: kept.or_else(|| new.clone()),
            old: old.clone(),
            is_copy: false,
        };
        write_change(output, &change, (&self.diff.old, &applied), PATCH_CONTEXT)
    }

    /// The selected lines without anything else.
    fn text(&self) -> String {
        let hunks = self.diff.hunks.iter();
        let lines = hunks.flat_map(|hunk| lines_of(&self.diff, hunk));
        let mut text = String::new();
        for (version, line) in lines {
            if self.lines.contains(version, line) {
                text.push_str(&self.diff.line_text(version, line));
                text.push('\n');
            }
        }
        text
    }
}

fn copy_patch(files: Vec<PickedFile>, env: &mut Env<'_>) {
    let job = env.spawner.spawn(move |_, _| {
        let mut patch = Vec::new();
        for file in files {
            let result = file.write_patch(&mut patch);
            result.map_err(|error| Notice::error("The patch could not be written", &error))?;
        }
        // With any byte of it changed, git would refuse the patch.
        let text = String::from_utf8(patch)
            .map_err(|_| Notice::error("The patch was not copied", &NOT_TEXT))?;
        Ok(Outcome::then(move |env| env.emit(Effect::CopyText(text))))
    });
    env.emit(Effect::Await(job));
}

impl DiffView {
    /// Show other files, all of them open. What has been read of a file that was there already
    /// stays until it is known what became of it.
    pub(crate) fn offer(&mut self, offers: Vec<Offer>, env: &Env<'_>) {
        let path = |change: &FileChange| change.path().cloned().unwrap_or_default();
        let known = mem::take(&mut self.files).into_iter();
        let mut known: HashMap<_, _> = known.map(|file| (path(&file.change), file)).collect();
        let count = known.len();
        let files = offers
            .into_iter()
            .map(|offer| match known.remove(&path(&offer.change)) {
                Some(mut file) => {
                    file.renew(offer);
                    file
                }
                None => FileBlock::offered(offer),
            });
        self.files = files.collect();
        if known.len() == count {
            self.scroll.jump(0);
            (self.walk.cursor, self.walk.goal) = (None, None);
        }
        self.count_lines(env);
    }

    pub(crate) fn has_picks(&self) -> bool {
        let mut files = self.files.iter();
        files.any(|file| !file.picks.lines.is_empty())
    }

    pub(crate) fn clear_picks(&mut self) {
        self.files.iter_mut().for_each(|file| file.picks.clear());
    }

    /// The files in which lines are selected.
    pub(crate) fn picked(&self) -> Vec<PickedFile> {
        self.files.iter().filter_map(FileBlock::picked).collect()
    }

    /// Draw the menu of the selected lines.
    pub(super) fn show_pick_menu(&self, responses: &[Response], env: &mut Env<'_>) {
        for response in responses {
            context_menu(response, |ui| {
                let can_copy = self.has_picks();
                let copy = Button::new("Copy selected lines").shortcut_text("Ctrl+C");
                if ui.add_enabled(can_copy, copy).clicked()
                    && let Some(text) = self.picked_text()
                {
                    env.emit(Effect::CopyText(text));
                }
                let copy = Button::new("Copy selected lines as patch");
                if ui.add_enabled(can_copy, copy).clicked() {
                    copy_patch(self.picked(), env);
                }
            });
        }
    }

    /// The text of the selected lines, if there are any.
    pub(super) fn picked_text(&self) -> Option<String> {
        let texts: Vec<String> = self.picked().iter().map(PickedFile::text).collect();
        (!texts.is_empty()).then(|| texts.concat())
    }
}

impl FileBlock {
    fn offered(offer: Offer) -> Self {
        let mut file = Self::new(offer.change, true);
        file.role = offer.role;
        file
    }

    /// Look whether the file is another one by now, the next time that it is seen.
    fn renew(&mut self, offer: Offer) {
        self.change = offer.change;
        self.role = offer.role;
        self.renewal = Renewal::Due;
        self.image.doubt();
    }

    fn picked(&self) -> Option<PickedFile> {
        let diff = self.diff().filter(|_| !self.picks.lines.is_empty())?;
        let (change, lines) = (Arc::clone(&self.change), self.picks.lines.clone());
        Some(PickedFile::new(change, Arc::clone(diff), lines))
    }
}

#[cfg(test)]
mod tests;
