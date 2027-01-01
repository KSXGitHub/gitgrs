use super::{DiffView, file::FileBlock, header};
use crate::text::Grid;
use egui::{Key, Modifiers, Ui};
use gitgrs_viewport::block_at;

/// The change that the keyboard is at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Cursor {
    file: usize,
    /// Nothing in a file without lines.
    block: Option<usize>,
}

/// Where to go once the lines of the file are there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Goal {
    file: usize,
    end: End,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum End {
    First,
    Last,
}

/// Which change to go to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Step {
    Next,
    Previous,
    /// To one end of the file.
    To(End),
}

/// The point of the content where the screen starts, and how many points it shows.
#[derive(Clone, Copy)]
struct Screen {
    top: u64,
    height: u64,
}

impl DiffView {
    /// Go from change to change, and fold or unfold everything. What is before the first change is
    /// left to somebody else.
    pub(crate) fn react_to_keys(&mut self, ui: &Ui) {
        let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
        let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        for (key, is_open) in [(Key::ArrowUp, false), (Key::ArrowDown, true)] {
            if pressed(command_shift, key) {
                self.fold_all(is_open);
            }
        }
        let command_alt = Modifiers::COMMAND | Modifiers::ALT;
        if pressed(command_alt, Key::ArrowUp) {
            self.walk.steps.push_back(Step::To(End::First));
        } else if pressed(command_alt, Key::ArrowDown) {
            self.walk.steps.push_back(Step::To(End::Last));
        } else if pressed(Modifiers::ALT, Key::ArrowDown) {
            self.walk.steps.push_back(Step::Next);
        } else if self.can_go_back() && pressed(Modifiers::ALT, Key::ArrowUp) {
            self.walk.steps.push_back(Step::Previous);
        }
    }

    /// Hide or show the unchanged lines if the whole files are shown, and every file otherwise.
    fn fold_all(&mut self, is_open: bool) {
        if self.options.context.is_none() {
            self.anchor.kept = self.anchor.first;
            let files = self.files.iter_mut();
            files.for_each(|file| file.open_folds(is_open));
        } else {
            self.open_all(is_open);
        }
    }

    fn can_go_back(&self) -> bool {
        self.walk
            .cursor
            .is_some_and(|cursor| cursor.file > 0 || cursor.block.is_some_and(|block| block > 0))
    }

    /// Do the steps that were asked for, and bring where they lead on screen. A step waits
    /// until the one before it has arrived.
    pub(super) fn move_cursor(&mut self, ends: &[u64], grid: &Grid, height: f32) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let screen = Screen {
            top: self.scroll.top(),
            height: height as u64,
        };
        loop {
            if let Some(goal) = self.walk.goal {
                self.reach(goal, ends, grid, screen);
            }
            if self.walk.goal.is_some() {
                break;
            }
            let Some(step) = self.walk.steps.pop_front() else {
                break;
            };
            self.take_step(step, ends, grid, screen);
        }
        let cursor = self.walk.cursor;
        for (index, file) in self.files.iter_mut().enumerate() {
            let here = cursor.filter(|cursor| cursor.file == index);
            file.current = here.and_then(|cursor| cursor.block);
        }
    }

    fn take_step(&mut self, step: Step, ends: &[u64], grid: &Grid, screen: Screen) {
        let Some(cursor) = self.walk.cursor else {
            let file = block_at(ends, screen.top).saturating_sub(1);
            let end = if step == Step::To(End::Last) {
                End::Last
            } else {
                End::First
            };
            return self.go_to(file, end);
        };
        let file = self.files.get(cursor.file);
        let count = file.and_then(FileBlock::block_count).unwrap_or_default();
        let block = match step {
            Step::To(end) => return self.go_to(cursor.file, end),
            Step::Next => {
                let next = cursor.block.map(|block| block.saturating_add(1));
                match next.filter(|next| *next < count) {
                    Some(next) => next,
                    None => return self.go_to(cursor.file.saturating_add(1), End::First),
                }
            }
            Step::Previous => match cursor.block.and_then(|block| block.checked_sub(1)) {
                Some(previous) => previous,
                None => {
                    let previous = cursor.file.checked_sub(1);
                    return previous
                        .into_iter()
                        .for_each(|file| self.go_to(file, End::Last));
                }
            },
        };
        self.walk.cursor = Some(Cursor {
            block: Some(block),
            ..cursor
        });
        self.reveal_cursor(ends, grid, screen);
    }

    fn go_to(&mut self, file: usize, end: End) {
        if let Some(block) = self.files.get_mut(file) {
            block.is_open = true;
            self.walk.goal = Some(Goal { file, end });
        }
    }

    /// Put the cursor where it is to go if the file has been read, and have it read otherwise.
    fn reach(&mut self, goal: Goal, ends: &[u64], grid: &Grid, screen: Screen) {
        let file = self.files.get(goal.file).filter(|file| file.is_open);
        let Some(file) = file else {
            self.walk.goal = None;
            return;
        };
        let Some(count) = file.block_count() else {
            // A file is read once it is on screen.
            let top = ends.get(goal.file).copied().unwrap_or_default();
            return self.scroll.jump(top);
        };
        self.walk.goal = None;
        self.walk.cursor = Some(Cursor {
            file: goal.file,
            block: match goal.end {
                End::First => (count > 0).then_some(0),
                End::Last => count.checked_sub(1),
            },
        });
        self.reveal_cursor(ends, grid, screen);
    }

    /// Scroll until the cursor is a third of the height from the top, unless it is well in
    /// sight.
    fn reveal_cursor(&mut self, ends: &[u64], grid: &Grid, screen: Screen) {
        let Some(cursor) = self.walk.cursor else {
            return;
        };
        let top = ends.get(cursor.file).copied().unwrap_or_default();
        let header = u64::from(header::HEIGHT);
        let file = self.files.get(cursor.file);
        let offset = file
            .zip(cursor.block)
            .and_then(|(file, block)| file.top_of(block, grid));
        let Some(offset) = offset else {
            return self.scroll.jump(top);
        };
        let line = top.saturating_add(header).saturating_add(offset);
        let margin = u64::from(grid.row_height());
        let highest = screen.top.saturating_add(header).saturating_add(margin);
        let lowest = screen
            .top
            .saturating_add(screen.height)
            .saturating_sub(margin * 2);
        if line < highest || line > lowest {
            self.scroll.jump(line.saturating_sub(screen.height / 3));
        }
    }
}
