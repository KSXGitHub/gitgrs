use super::{
    files::Section,
    listing::{Listing, Row},
};
use std::collections::BTreeSet;

/// The files that the user has selected, all of them in one section.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Choice {
    pub(super) section: Section,
    /// Whether the header is selected, which stands for everything under it.
    pub(super) is_whole: bool,
    items: BTreeSet<usize>,
    /// Where a range of items starts.
    anchor: Option<usize>,
    /// The row that the keyboard is at.
    pub(super) cursor: Option<Row>,
}

/// What selecting a row does to what was selected before.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Manner {
    Replace,
    /// Add the row, or take it out.
    Toggle,
    /// Select everything up to the row.
    Extend,
}

impl Choice {
    /// Everything in a section.
    pub(super) fn whole(section: Section) -> Self {
        Self {
            section,
            is_whole: true,
            cursor: Some(Row::Header(section)),
            ..Self::default()
        }
    }

    /// Nothing, while the keyboard is at `cursor`.
    pub(super) fn nothing(section: Section, cursor: Option<Row>) -> Self {
        Self {
            section,
            cursor,
            ..Self::default()
        }
    }

    /// Some items of a section, of which the keyboard is at `cursor`.
    pub(super) fn of(section: Section, items: Vec<usize>, cursor: Option<usize>) -> Self {
        let cursor = cursor
            .filter(|item| items.contains(item))
            .or_else(|| items.first().copied());
        Self {
            section,
            is_whole: false,
            items: items.into_iter().collect(),
            anchor: cursor,
            cursor: cursor.map(|item| Row::Item(section, item)),
        }
    }

    /// Whether an item of the section is selected, on its own or along with the header.
    pub(super) fn holds(&self, item: usize) -> bool {
        self.is_whole || self.items.contains(&item)
    }

    /// Whether a row is drawn as a selected one.
    pub(super) fn is_selected(&self, row: Row) -> bool {
        match row {
            Row::Header(section) => self.is_whole && self.section == section,
            Row::Item(section, item) => self.section == section && self.items.contains(&item),
            Row::Placeholder(_) => false,
        }
    }

    /// Whether a row is selected, or stands under a header that is.
    pub(super) fn covers(&self, row: Row) -> bool {
        match row {
            Row::Item(section, item) => self.section == section && self.holds(item),
            Row::Header(_) | Row::Placeholder(_) => self.is_selected(row),
        }
    }

    fn takes_several(&self, section: Section) -> bool {
        self.section == section && !self.is_whole && section != Section::Submodule
    }
}

impl Listing {
    /// Select a row, unless it is one that cannot be selected.
    pub(super) fn select(&mut self, row: Row, manner: Manner) {
        let (section, item) = match row {
            Row::Header(section) if section.is_selectable() => {
                self.choice = Choice::whole(section);
                return;
            }
            Row::Item(section, item) => (section, item),
            Row::Header(_) | Row::Placeholder(_) => return,
        };
        let anchor = self.choice.anchor;
        match (manner, anchor) {
            (Manner::Toggle, _) if self.choice.takes_several(section) => {
                let choice = &mut self.choice;
                if !choice.items.remove(&item) {
                    choice.items.insert(item);
                }
                choice.anchor = Some(item);
            }
            (Manner::Extend, Some(anchor)) if self.choice.takes_several(section) => {
                let range = anchor.min(item)..=anchor.max(item);
                let visible = self.visible(section).iter().copied();
                let items = visible.filter(|item| range.contains(item)).collect();
                self.choice.items = items;
            }
            _ => self.choice = Choice::of(section, vec![item], None),
        }
        self.choice.cursor = Some(row);
    }

    /// Select every file of the section on its own.
    pub(super) fn select_all(&mut self) {
        let section = self.choice.section;
        let items = self.visible(section).to_vec();
        if section != Section::Submodule && !items.is_empty() {
            let cursor = match self.choice.cursor {
                Some(Row::Item(_, item)) => Some(item),
                _ => None,
            };
            self.choice = Choice::of(section, items, cursor);
        }
    }
}
