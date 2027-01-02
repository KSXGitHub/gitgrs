use super::{
    choice::Choice,
    files::{Files, Item, PerSection, Section},
};
use bstr::ByteSlice;
use gitgrs_git::RepoPath;
use std::{collections::HashSet, mem};

/// A row of the list of changed files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Row {
    Header(Section),
    /// The item of a section with this index, whether or not others are filtered out.
    Item(Section, usize),
    /// Says that there is nothing in the section.
    Placeholder(Section),
}

/// What a row stands for, which stays the same when other rows come or go.
#[derive(Debug, Hash)]
pub(super) enum RowKey<'listing> {
    Header(Section),
    File(Section, &'listing RepoPath),
    Placeholder(Section),
}

/// The changed files that the filter lets through, and the chosen ones among them.
#[derive(Default)]
pub(super) struct Listing {
    pub(super) files: Files,
    filter: String,
    /// The indices of the items that the filter lets through.
    visible: PerSection<Vec<usize>>,
    pub(super) choice: Choice,
}

/// How far to move in the list, in rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Motion {
    Up(usize),
    Down(usize),
}

impl Row {
    pub(super) fn section(self) -> Section {
        match self {
            Self::Header(section) | Self::Item(section, _) | Self::Placeholder(section) => section,
        }
    }

    pub(super) fn is_selectable(self) -> bool {
        match self {
            Self::Header(section) => section.is_selectable(),
            Self::Item(..) => true,
            Self::Placeholder(_) => false,
        }
    }
}

impl Listing {
    fn update_visible(&mut self) {
        let wanted = self.filter.as_bytes();
        self.visible = self.files.lists.map(|items| {
            let items = items.iter().enumerate();
            let shown = items.filter(|(_, item)| item.path.as_bstr().contains_str(wanted));
            shown.map(|(index, _)| index).collect()
        });
    }

    /// Show only the files with this text in their path. Returns whether that is another one
    /// than before.
    pub(super) fn set_filter(&mut self, filter: &str) -> bool {
        let is_new = self.filter != filter;
        if is_new {
            filter.clone_into(&mut self.filter);
            self.update_visible();
        }
        is_new
    }

    pub(super) fn visible(&self, section: Section) -> &[usize] {
        self.visible.get(section)
    }

    pub(super) fn item(&self, section: Section, index: usize) -> Option<&Item> {
        self.files.lists.get(section).get(index)
    }

    /// How many rows are under the header of a section.
    fn rows_of(&self, section: Section) -> usize {
        self.visible(section).len().max(1)
    }

    pub(super) fn row_count(&self) -> usize {
        let rows = |section| self.rows_of(section).saturating_add(1);
        self.files.sections().map(rows).sum()
    }

    pub(super) fn row(&self, index: usize) -> Option<Row> {
        let mut rest = index;
        for section in self.files.sections() {
            let Some(below) = rest.checked_sub(1) else {
                return Some(Row::Header(section));
            };
            if below < self.rows_of(section) {
                let item = self.visible(section).get(below);
                let row = item.map(|item| Row::Item(section, *item));
                return Some(row.unwrap_or(Row::Placeholder(section)));
            }
            rest = below.saturating_sub(self.rows_of(section));
        }
        None
    }

    pub(super) fn key(&self, index: usize) -> Option<RowKey<'_>> {
        Some(match self.row(index)? {
            Row::Header(section) => RowKey::Header(section),
            Row::Item(section, index) => RowKey::File(section, &self.item(section, index)?.path),
            Row::Placeholder(section) => RowKey::Placeholder(section),
        })
    }

    /// Where a row is, unless the filter leaves it out.
    pub(super) fn position(&self, row: Row) -> Option<usize> {
        let before = self
            .files
            .sections()
            .take_while(|section| *section != row.section());
        let header: usize = before
            .map(|section| self.rows_of(section).saturating_add(1))
            .sum();
        let below = match row {
            Row::Header(_) => return Some(header),
            Row::Placeholder(_) => 0,
            Row::Item(section, item) => self.visible(section).binary_search(&item).ok()?,
        };
        Some(header.saturating_add(below).saturating_add(1))
    }

    /// The row that a motion ends at, which is one that can be selected.
    pub(super) fn moved(&self, from: Option<Row>, motion: Motion) -> Option<Row> {
        let last = self.row_count().checked_sub(1)?;
        let start = from.and_then(|row| self.position(row));
        let (goal, is_up) = match (start, motion) {
            (None, _) => (0, false),
            (Some(start), Motion::Up(rows)) => (start.saturating_sub(rows), true),
            (Some(start), Motion::Down(rows)) => (start.saturating_add(rows).min(last), false),
        };
        let selectable = |row: &Row| row.is_selectable();
        let above = || (0..=goal).rev().filter_map(|index| self.row(index));
        let below = || (goal..=last).filter_map(|index| self.row(index));
        if is_up {
            above().chain(below()).find(selectable)
        } else {
            below().chain(above()).find(selectable)
        }
    }

    /// The chosen items that the filter lets through.
    pub(super) fn chosen(&self) -> Vec<&Item> {
        let section = self.choice.section;
        let visible = self.visible(section).iter();
        let chosen = visible.filter(|index| self.choice.holds(**index));
        chosen
            .filter_map(|index| self.item(section, *index))
            .collect()
    }

    /// Show other files, and choose those with the same paths as before.
    ///
    /// A file that was just staged is found in the other section. If no path is left, nothing is
    /// chosen, because the next key would stage or discard whatever is chosen instead. A header
    /// stays chosen.
    pub(super) fn update(&mut self, files: Files) {
        let old = mem::replace(&mut self.files, files);
        let choice = mem::take(&mut self.choice);
        self.update_visible();
        let paths: HashSet<&RepoPath> = {
            let items = old.lists.get(choice.section).iter().enumerate();
            let chosen = items.filter(|(index, _)| choice.holds(*index));
            chosen.map(|(_, item)| &item.path).collect()
        };
        let cursor = choice.cursor.and_then(|row| match row {
            Row::Item(section, index) => old.lists.get(section).get(index),
            Row::Header(_) | Row::Placeholder(_) => None,
        });
        if choice.is_whole && !self.files.lists.get(choice.section).is_empty() {
            self.choice = Choice::whole(choice.section);
            return;
        }
        let elsewhere = Section::ALL.into_iter();
        let found = [choice.section]
            .into_iter()
            .chain(elsewhere)
            .map(|section| (section, self.find(section, &paths)))
            .find(|(_, items)| !items.is_empty());
        self.choice = match found {
            Some((section, items)) => {
                let cursor = cursor.and_then(|item| self.index_of(section, &item.path));
                Choice::of(section, items, cursor)
            }
            None if choice.is_whole => Choice::whole(choice.section),
            None => Choice::nothing(choice.section, self.row_near(choice.cursor)),
        };
    }

    /// Choose what to look at first.
    pub(super) fn start(&mut self, files: Files) {
        self.files = files;
        self.update_visible();
        let is_settled = self.files.lists.unstaged.is_empty();
        self.choice = Choice::whole(if is_settled {
            Section::Staged
        } else {
            Section::Unstaged
        });
    }

    /// The row that is now where an item was, or else the last one before it. It is the header
    /// if the section has become empty.
    fn row_near(&self, row: Option<Row>) -> Option<Row> {
        let Row::Item(section, index) = row? else {
            return row;
        };
        let visible = self.visible(section);
        let after = visible.iter().find(|item| **item >= index);
        let item = after.or_else(|| visible.last());
        match item {
            Some(item) => Some(Row::Item(section, *item)),
            None => section.is_selectable().then_some(Row::Header(section)),
        }
    }

    fn find(&self, section: Section, paths: &HashSet<&RepoPath>) -> Vec<usize> {
        let items = self.files.lists.get(section).iter().enumerate();
        let found = items.filter(|(_, item)| paths.contains(&item.path));
        found.map(|(index, _)| index).collect()
    }

    fn index_of(&self, section: Section, path: &RepoPath) -> Option<usize> {
        let mut items = self.files.lists.get(section).iter();
        items.position(|item| item.path == *path)
    }
}

#[cfg(test)]
mod tests;
