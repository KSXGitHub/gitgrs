use gix::{
    ObjectId,
    index::{
        Entry,
        entry::{Flags, Mode, Stage},
    },
    objs::tree::EntryMode,
};

/// What a tree or the index holds at a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Content {
    pub(crate) mode: Mode,
    pub(crate) id: ObjectId,
}

impl Content {
    pub(crate) fn of_tree_entry(mode: EntryMode, id: ObjectId) -> Self {
        Self {
            mode: mode.into(),
            id,
        }
    }

    pub(crate) fn is_submodule(&self) -> bool {
        self.mode == Mode::COMMIT
    }
}

impl From<&Entry> for Content {
    fn from(entry: &Entry) -> Self {
        Self {
            mode: entry.mode,
            id: entry.id,
        }
    }
}

/// The three sides of a path that a merge could not settle.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Sides {
    pub(crate) base: Option<Content>,
    pub(crate) ours: Option<Content>,
    pub(crate) theirs: Option<Content>,
}

impl Sides {
    pub(crate) fn stages(self) -> impl Iterator<Item = (Stage, Content)> {
        [
            (Stage::Base, self.base),
            (Stage::Ours, self.ours),
            (Stage::Theirs, self.theirs),
        ]
        .into_iter()
        .filter_map(|(stage, content)| Some((stage, content?)))
    }

    pub(crate) fn add(&mut self, stage: Stage, content: Content) {
        match stage {
            Stage::Unconflicted => {}
            Stage::Base => self.base = Some(content),
            Stage::Ours => self.ours = Some(content),
            Stage::Theirs => self.theirs = Some(content),
        }
    }
}

/// What the index has to hold at a path after an operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Staged {
    Nothing,
    Content(Content),
    Conflict(Sides),
}

impl Staged {
    pub(crate) fn of(content: Option<Content>) -> Self {
        match content {
            Some(content) => Self::Content(content),
            None => Self::Nothing,
        }
    }

    pub(crate) fn entries(self) -> Vec<(Stage, Content)> {
        match self {
            Self::Nothing => Vec::new(),
            Self::Content(content) => vec![(Stage::Unconflicted, content)],
            Self::Conflict(sides) => sides.stages().collect(),
        }
    }
}

/// The bits of an entry that describe how the user wants a path treated rather
/// than what it holds.
pub(crate) fn lasting_flags(flags: Flags) -> Flags {
    flags & (Flags::ASSUME_VALID | Flags::SKIP_WORKTREE)
}
